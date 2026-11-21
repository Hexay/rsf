//! `FIMSpace.FTools.FimpIK_Limb` (+ `FIK_ProcessorBase`, `FIK_IKBoneBase`): the 3-bone leg solver.
//! The horse's legs have no feet bone (`BoneFeet` null), so `SetLegWithFeet`/`OffsetHeel` are absent.

use rsf_unity::mathf;
use rsf_unity::unity::{self as u, native};

use super::ik_bone::{HintMode, IkBone};
use super::skeleton::{Bone, Skeleton};
use super::{LegsEnv, Quat, Vec3, v3};

/// `FimpIK_Limb` without feet.
#[derive(Debug, Clone, PartialEq)]
pub struct IkLimb {
    pub bones: [IkBone; 3],
    pub ik_weight: f32,
    pub ik_target_position: Vec3,
    pub ik_target_rotation: Quat,
    pub call_pre_calibrate: bool,
    pub full_length: f32,
    pub initialized: bool,
    pub start_bone_rotation_offset: Quat,
    pub feet_stretch_sensitivity: f32,
    pub feet_stretch_limit: f32,
    pub feet_fade_quicker: f32,
    pub disable_feet: bool,
    pub is_right: bool,
    every_is_child: bool,
    pub(super) has_root: bool,
    pub manual_hint_position_weight: f32,
    pub ik_manual_hint_position: Vec3,
    pub use_end_bone_mapping: bool,
    pub(super) internal_rotation_weight_mul: f32,
    pub ik_position_weight: f32,
    pub foot_rotation_weight: f32,
    pub auto_hint_mode: HintMode,
    target_elbow_normal: Vec3,
    pub(super) late_end_bone_rotation: Quat,
    post_ik_animator_end_bone_rot: Quat,
    pub extra_hint_adjustement_offset: Vec3,
    pub inverse_hint: bool,
    pub end_bone_mapping: Quat,
    pub scale_reference: f32,
    pub root: Option<Bone>,
    /// `EndParentIKBone` when it is not `MiddleIKBone` (`!everyIsChild`).
    pub end_parent: Option<IkBone>,
}

impl IkLimb {
    /// port: FIMSpace.FTools.FimpIK_Limb.SetBones(Transform,Transform,Transform) — with the field
    /// initializers of `new FimpIK_Limb()`.
    pub fn set_bones(sk: &Skeleton, start: Bone, mid: Bone, end: Bone) -> Self {
        let mut bones = [IkBone::new(sk, start), IkBone::new(sk, mid), IkBone::new(sk, end)];
        bones[0].set_child(sk, mid);
        bones[1].set_child(sk, end);
        Self {
            bones,
            ik_weight: 1.0,
            ik_target_position: sk.position(end),
            ik_target_rotation: sk.rotation(end),
            call_pre_calibrate: true,
            full_length: 0.0,
            initialized: false,
            start_bone_rotation_offset: Quat::IDENTITY,
            feet_stretch_sensitivity: 1.0,
            feet_stretch_limit: 1.0,
            feet_fade_quicker: 1.0,
            disable_feet: false,
            is_right: false,
            every_is_child: true,
            has_root: false,
            manual_hint_position_weight: 0.0,
            ik_manual_hint_position: Vec3::ZERO,
            use_end_bone_mapping: true,
            internal_rotation_weight_mul: 1.0,
            ik_position_weight: 1.0,
            foot_rotation_weight: 1.0,
            auto_hint_mode: HintMode::MiddleForward,
            target_elbow_normal: v3(1.0, 0.0, 0.0),
            late_end_bone_rotation: Quat::default(),
            post_ik_animator_end_bone_rot: Quat::default(),
            extra_hint_adjustement_offset: Vec3::ZERO,
            inverse_hint: false,
            end_bone_mapping: Quat::default(),
            scale_reference: 0.0,
            root: None,
            end_parent: None,
        }
    }

    pub(super) fn pos(&self, sk: &Skeleton, i: usize) -> Vec3 {
        sk.position(self.bones[i].bone)
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.Init(Transform) — `Application.isPlaying` is true on a
    /// server.
    pub fn init(&mut self, sk: &Skeleton, root: Bone) {
        self.start_bone_rotation_offset = Quat::IDENTITY;
        if self.initialized {
            return;
        }
        let (s, m, e) = (self.pos(sk, 0), self.pos(sk, 1), self.pos(sk, 2));
        let c = u::cross_v(m - s, e - m);
        if !u::eq_v(c, Vec3::ZERO) {
            self.target_elbow_normal = c;
        }
        self.full_length = 0.0;
        let n = self.target_elbow_normal;
        self.bones[0].init(sk, root, m, n);
        self.bones[1].init(sk, root, e, n);
        self.bones[2].init(sk, root, e + (e - m), n);
        self.full_length = self.bones[0].bone_length + self.bones[1].bone_length;
        self.refresh_default_flex_normal(sk);
        self.every_is_child = sk.parent(self.bones[2].bone) == Some(self.bones[1].bone) && sk.parent(self.bones[1].bone) == Some(self.bones[0].bone);
        self.set_root_reference(sk, root);
        self.initialized = true;
        if !self.every_is_child {
            // TODO(exact): `new IKBone(EndIKBone.transform.parent)` for a null parent throws in vanilla.
            self.end_parent = sk.parent(self.bones[2].bone).map(|p| IkBone::new(sk, p));
        }
    }

    /// `FimpIK_Limb.SetRootReference(Transform)`
    fn set_root_reference(&mut self, sk: &Skeleton, root: Bone) {
        let _ = sk;
        self.root = Some(root);
        let end = &self.bones[2];
        self.end_bone_mapping = native::from_to_rotation_q(end.right, v3(1.0, 0.0, 0.0));
        self.end_bone_mapping = u::mul(self.end_bone_mapping, native::from_to_rotation_q(end.up, Vec3::UP));
        self.has_root = true;
    }

    /// `FimpIK_Limb.RefreshDefaultFlexNormal()`
    fn refresh_default_flex_normal(&mut self, sk: &Skeleton) {
        let (s, m, e) = (self.pos(sk, 0), self.pos(sk, 1), self.pos(sk, 2));
        let c = u::cross_v(m - s, e - m);
        if !u::eq_v(c, Vec3::ZERO) {
            self.target_elbow_normal = c;
        }
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.GetCurrentLegToAnkleLength()
    fn current_leg_to_ankle_length(&self, sk: &Skeleton) -> f32 {
        let (s, m, e) = (self.pos(sk, 0), self.pos(sk, 1), self.pos(sk, 2));
        (f64::from(mathf::EPSILON) + f64::from(u::magnitude(s - m)) + f64::from(u::magnitude(m - e))) as f32
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.GetStretchValue(Vector3)
    pub fn stretch_value(&self, sk: &Skeleton, target: Vec3) -> f32 {
        u::magnitude(self.pos(sk, 0) - target) / self.current_leg_to_ankle_length(sk)
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.GetNotStretchedPositionTowards(Vector3,Single)
    pub fn not_stretched_position_towards(&self, sk: &Skeleton, target: Vec3, max_stretch: f32) -> Vec3 {
        let s = self.pos(sk, 0);
        let v = target - s;
        s + u::normalized_v(v) * (f64::from(self.current_leg_to_ankle_length(sk)) * f64::from(max_stretch)) as f32
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.ApplyMaxStretchingPreprocessing(Single,Single) — no feet.
    pub fn apply_max_stretching_preprocessing(&mut self, sk: &Skeleton, max_stretch: f32, allow_rotation_fadeout: f32) {
        if !(max_stretch < 1.1) {
            return;
        }
        let s = self.pos(sk, 0);
        let magnitude = u::magnitude(s - self.ik_target_position);
        let length = self.current_leg_to_ankle_length(sk);
        let num = magnitude / length;
        if num > max_stretch {
            let num6 = max_stretch * length;
            self.ik_target_position = s + u::normalized_v(self.ik_target_position - s) * num6;
            if allow_rotation_fadeout > 0.0 {
                let num7 = mathf::clamp01((num - max_stretch) * allow_rotation_fadeout);
                self.internal_rotation_weight_mul = 1.0 - num7;
            }
        } else {
            self.internal_rotation_weight_mul = 1.0;
        }
    }

    /// port: FIMSpace.FTools.FIK_ProcessorBase.PreCalibrate()
    /// port: FIMSpace.FTools.FimpIK_Limb.PreCalibrate()
    pub fn pre_calibrate(&mut self, sk: &mut Skeleton) {
        if self.call_pre_calibrate {
            for b in &self.bones {
                sk.set_local_rotation(b.bone, b.initial_local_rotation);
            }
        }
        self.scale_reference = u::magnitude(self.pos(sk, 0) - self.pos(sk, 1));
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.RefreshAnimatorCoords()
    fn refresh_animator_coords(&mut self, sk: &Skeleton) {
        for b in &mut self.bones {
            b.capture_source_animation(sk);
        }
        if !self.every_is_child
            && let Some(p) = &mut self.end_parent
        {
            p.capture_source_animation(sk);
        }
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.Refresh()
    fn refresh(&mut self, sk: &Skeleton) {
        self.refresh_animator_coords(sk);
        if !self.every_is_child {
            let e = self.pos(sk, 2);
            let n = self.target_elbow_normal;
            self.bones[1].refresh_orientations(sk, e, n);
        }
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.Update()
    pub fn update(&mut self, sk: &mut Skeleton, env: &dyn LegsEnv) {
        if !self.initialized {
            return;
        }
        self.refresh(sk);
        let num = self.ik_position_weight * self.ik_weight;
        self.bones[0].sqr_magn = u::sqr_magnitude(self.pos(sk, 1) - self.pos(sk, 0));
        self.bones[1].sqr_magn = u::sqr_magnitude(self.pos(sk, 2) - self.pos(sk, 1));
        self.target_elbow_normal = self.default_flex_normal(sk, env);
        if !u::eq_v(self.extra_hint_adjustement_offset, Vec3::ZERO) {
            let end = self.bones[2].bone;
            let to = self.calculate_elbow_normal_to_position(sk, sk.position(end) + u::rotate(sk.rotation(end), self.extra_hint_adjustement_offset));
            self.target_elbow_normal = u::normalized_v(env.u_lerp_v(self.target_elbow_normal, to, u::magnitude(self.extra_hint_adjustement_offset)));
        }
        let hint = if self.inverse_hint { -self.target_elbow_normal } else { self.target_elbow_normal };
        let mut v = self.orientation_direction(sk, self.ik_target_position, hint);
        if u::eq_v(v, Vec3::ZERO) {
            v = self.pos(sk, 1) - self.pos(sk, 0);
        }
        if num > 0.0 {
            let mut q = u::mul(self.bones[0].get_rotation(v, self.target_elbow_normal), self.start_bone_rotation_offset);
            if num < 1.0 {
                q = env.u_lerp_unclamped_q(self.bones[0].src_rotation, q, num);
            }
            sk.set_rotation(self.bones[0].bone, q);
            let mid = &self.bones[1];
            let mut q2 = mid.get_rotation(self.ik_target_position - sk.position(mid.bone), mid.current_orientation_normal(sk));
            if num < 1.0 {
                q2 = env.u_lerp_unclamped_q(mid.src_rotation, q2, num);
            }
            sk.set_rotation(mid.bone, q2);
        }
        self.post_ik_animator_end_bone_rot = sk.rotation(self.bones[2].bone);
        self.end_bone_rotation(sk, env);
    }

    /// port: FIMSpace.FTools.FimpIK_Limb.EndBoneRotation()
    fn end_bone_rotation(&mut self, sk: &mut Skeleton, env: &dyn LegsEnv) {
        let end = self.bones[2].bone;
        let num = (f64::from(self.foot_rotation_weight) * f64::from(self.ik_weight) * f64::from(self.internal_rotation_weight_mul)) as f32;
        if num > 0.0 {
            let target = if self.use_end_bone_mapping { u::mul(self.ik_target_rotation, self.end_bone_mapping) } else { self.ik_target_rotation };
            let q = if num < 1.0 { env.u_slerp_unclamped_q(self.post_ik_animator_end_bone_rot, target, num) } else { target };
            sk.set_rotation(end, q);
        }
        self.late_end_bone_rotation = sk.rotation(end);
    }
}
