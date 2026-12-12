//! `LegsAnimator.HipsReference`: the main hips (`HipsSetup`) and each extra hub (`HipsHubs`, the
//! horse's spine_3). Methods that read the owner are `LegsAnimator` methods taking a [`HipsId`];
//! the offsets they compute are in `hips_adjust`.

use rsf_unity::mathf;
use rsf_unity::unity as u;

use super::animator::{HipsId, LegsAnimator};
use super::hubs::HubBackbone;
use super::muscle::{MuscleQ, MuscleSettings, MuscleV3};
use super::skeleton::{Bone, Skeleton};
use super::{Quat, Vec3};

/// `FIMSpace.FTools.UniRotateBone`: what the hips read of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UniRotate {
    pub bone: Bone,
    pub initial_local_position: Vec3,
    pub initial_local_rotation: Quat,
    pub from_parent_forward: Vec3,
}

impl UniRotate {
    /// `UniRotateBone(Transform, Transform)` — the fields its `PreCalibrate` and `GetFromParentForward`
    /// read; the axis/mapping fields nothing on this path reads are left out.
    pub fn new(sk: &Skeleton, bone: Bone, root: Bone) -> Self {
        let forward = sk.inverse_transform_direction(bone, sk.forward(root));
        let from_parent_forward = match sk.parent(bone) {
            Some(parent) => u::normalized_v(Self::from_parent_forward(sk, bone, parent)),
            None => forward,
        };
        Self { bone, initial_local_position: sk.local_position(bone), initial_local_rotation: sk.local_rotation(bone), from_parent_forward }
    }

    /// port: FIMSpace.FTools.UniRotateBone.GetFromParentForward()
    fn from_parent_forward(sk: &Skeleton, bone: Bone, parent: Bone) -> Vec3 {
        sk.inverse_transform_direction(bone, sk.position(bone) - sk.position(parent))
    }

    /// port: FIMSpace.FTools.UniRotateBone.PreCalibrate()
    pub fn pre_calibrate(&self, sk: &mut Skeleton) {
        sk.set_local_position(self.bone, self.initial_local_position);
        sk.set_local_rotation(self.bone, self.initial_local_rotation);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hips {
    pub bone: Bone,
    pub stability_local_adjustement: Vec3,
    pub(super) sd_stabil_adjustm: Vec3,
    pub(super) stretch_preventer_off: Vec3,
    pub(super) sd_step_height_adjust_offset: f32,
    pub(super) h_lowest_hit_leg: i32,
    pub(super) re_adjust_local: Vec3,
    pub(super) sd_readj: Vec3,
    pub(super) push_smoothed: Vec3,
    pub(super) sd_push_smoothed: Vec3,
    pub elasticity_blend: f32,
    pub muscle: MuscleV3,
    pub rot_muscle: MuscleQ,
    pub last_keyframe_position: Vec3,
    pub last_keyframe_local_position: Vec3,
    pub last_keyframe_rotation: Quat,
    pub last_keyframe_local_rotation: Quat,
    pub last_root_local_pos: Vec3,
    pub last_hips_height_diff: f32,
    pub init_hips_position_root_space: Vec3,
    pub initial_hips_height_local: f32,
    pub last_hips_rotation_offset_outside_info: Quat,
    init_local_pos: Vec3,
    init_local_rot: Quat,
    pub last_hips_offset: f32,
    pub step_height_adjust_offset: f32,
    pub extra_non_elastic_offset: Vec3,
    pub pre_hips_adjust_position: Vec3,
    pub child_legs: Vec<usize>,
    pub uni_rotate: Option<UniRotate>,
    pub hub_back_bones: Option<Vec<HubBackbone>>,
}

impl Hips {
    /// A `HipsReference` with its serialized fields (`new HipsReference()` for a hub: defaults, then
    /// `CopyMuscleSettingsFrom`).
    pub fn new(bone: Bone, elasticity_blend: f32, muscle: MuscleSettings, rot_muscle: MuscleSettings) -> Self {
        Self {
            bone,
            stability_local_adjustement: Vec3::ZERO,
            sd_stabil_adjustm: Vec3::ZERO,
            stretch_preventer_off: Vec3::ZERO,
            sd_step_height_adjust_offset: 0.0,
            h_lowest_hit_leg: -1,
            re_adjust_local: Vec3::ZERO,
            sd_readj: Vec3::ZERO,
            push_smoothed: Vec3::ZERO,
            sd_push_smoothed: Vec3::ZERO,
            elasticity_blend,
            muscle: MuscleV3::new(muscle),
            rot_muscle: MuscleQ::new(rot_muscle),
            last_keyframe_position: Vec3::ZERO,
            last_keyframe_local_position: Vec3::ZERO,
            last_keyframe_rotation: Quat::default(),
            last_keyframe_local_rotation: Quat::default(),
            last_root_local_pos: Vec3::ZERO,
            last_hips_height_diff: 0.0,
            init_hips_position_root_space: Vec3::ZERO,
            initial_hips_height_local: 0.0,
            last_hips_rotation_offset_outside_info: Quat::IDENTITY,
            init_local_pos: Vec3::ZERO,
            init_local_rot: Quat::default(),
            last_hips_offset: 0.0,
            step_height_adjust_offset: 0.0,
            extra_non_elastic_offset: Vec3::ZERO,
            pre_hips_adjust_position: Vec3::ZERO,
            child_legs: Vec::new(),
            uni_rotate: None,
            hub_back_bones: None,
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.GetHeightDiff(Single)
    pub fn height_diff(&self, root_space_height: f32) -> f32 {
        mathf::inverse_lerp_exact(0.0, self.initial_hips_height_local, root_space_height)
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.CopyMuscleSettingsFrom(HipsReference)
    pub fn copy_muscle_settings_from(&mut self, setup: &Hips) {
        self.muscle.settings = setup.muscle.settings;
    }
}

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.Initialize(LegsAnimator,Transform,Transform)
    pub fn hips_initialize(&mut self, h: HipsId, bone: Bone, root: Bone) {
        let init_root = self.sk.inverse_transform_point(root, self.sk.position(bone));
        let uni = UniRotate::new(&self.sk, bone, root);
        let (lp, lr) = (self.sk.local_position(bone), self.sk.local_rotation(bone));
        let hips = self.hips_mut(h);
        hips.bone = bone;
        hips.init_local_pos = lp;
        hips.init_local_rot = lr;
        hips.extra_non_elastic_offset = Vec3::ZERO;
        hips.stability_local_adjustement = Vec3::ZERO;
        hips.sd_stabil_adjustm = Vec3::ZERO;
        hips.init_hips_position_root_space = init_root;
        hips.initial_hips_height_local = init_root.y;
        hips.muscle.initialize(Vec3::ZERO);
        hips.rot_muscle.initialize(Quat::IDENTITY);
        hips.uni_rotate = Some(uni);
        self.hips_calibrate(h);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.Calibrate()
    pub fn hips_calibrate(&mut self, h: HipsId) {
        let bone = self.hips(h).bone;
        let p = self.sk.position(bone);
        let root_local = self.to_root_local(p);
        let (lp, lr, r) = (self.sk.local_position(bone), self.sk.local_rotation(bone), self.sk.rotation(bone));
        let keyframes: Option<Vec<Vec3>> = self.hips(h).hub_back_bones.as_ref().map(|b| b.iter().map(|b| self.sk.position(b.bone)).collect());
        let hips = self.hips_mut(h);
        hips.last_keyframe_position = p;
        hips.last_keyframe_local_position = lp;
        hips.last_keyframe_local_rotation = lr;
        hips.last_keyframe_rotation = r;
        hips.last_root_local_pos = root_local;
        hips.last_hips_height_diff = hips.height_diff(root_local.y);
        if let (Some(bones), Some(k)) = (&mut hips.hub_back_bones, keyframes) {
            for (b, p) in bones.iter_mut().zip(k) {
                b.calibrate(p);
            }
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.Reset()
    pub fn hips_reset(&mut self, h: HipsId) {
        self.hips_calibrate(h);
        self.hips_mut(h).last_hips_offset = 0.0;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.PreCalibrate()
    pub fn hips_pre_calibrate(&mut self, h: HipsId) {
        let hips = self.hips(h).clone();
        let Some(uni) = hips.uni_rotate else { return };
        // Vanilla restores the UniRotate pose twice outside FixedCalibrate.
        uni.pre_calibrate(&mut self.sk);
        if self.cfg.calibrate != super::config::Calibrate::FixedCalibrate {
            uni.pre_calibrate(&mut self.sk);
        } else {
            self.sk.set_local_position(hips.bone, hips.last_keyframe_local_position);
            self.sk.set_local_rotation(hips.bone, hips.last_keyframe_local_rotation);
        }
        if let Some(bones) = &hips.hub_back_bones {
            for b in bones {
                b.pre_calibrate(&mut self.sk);
            }
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.PrepareLegs()
    pub fn hips_prepare_legs(&mut self, h: HipsId) {
        let mut child = Vec::new();
        if !self.hips_hubs_using {
            child = (0..self.legs.len()).collect();
        } else {
            let bone = self.hips(h).bone;
            for i in 0..self.legs.len() {
                match self.hips_is_first_parent(i, bone) {
                    Some(true) => child.push(i),
                    None if h == HipsId::Setup => child.push(i),
                    _ => {}
                }
            }
        }
        for &i in &child {
            self.legs[i].parent_hub = h;
        }
        self.hips_mut(h).child_legs = child;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.IsFirstParent(Leg,Transform)
    fn hips_is_first_parent(&self, leg: usize, hub: Bone) -> Option<bool> {
        let mut t = Some(self.legs[leg].cfg.bone_start);
        while let Some(b) = t {
            if b == hub {
                return Some(true);
            }
            if b == self.cfg.hips || self.cfg.extra_hips_hubs.contains(&b) {
                return Some(false);
            }
            t = self.sk.parent(b);
        }
        None
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.PrepareHubBones()
    pub fn hips_prepare_hub_bones(&mut self, h: HipsId) {
        self.hips_prepare_legs(h);
        let mut bones = Vec::new();
        let mut front = self.hips(h).bone;
        let mut parent = self.sk.parent(front);
        while let Some(p) = parent {
            if self.hips_hubs.iter().any(|hub| hub.bone == p) {
                break;
            }
            bones.push(HubBackbone::new(&self.sk, p, front));
            if p == self.hips_setup.bone {
                break;
            }
            front = p;
            parent = self.sk.parent(p);
        }
        self.hips_mut(h).hub_back_bones = Some(bones);
    }

    /// `HipsReference.AnimateOffset` (identity).
    pub fn hips_animate_offset(hub_offset: Vec3) -> Vec3 {
        hub_offset
    }
}
