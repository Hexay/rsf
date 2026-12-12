//! `HipsReference.HipsHubBackbone` and `LegsAnimator.HipsHubs_*`: the extra hub (spine_3) follows
//! the hips' offset and bends the back bones between them (`EHipsHubsHandling.Detailed`).

use rsf_unity::mathf;
use rsf_unity::unity::{self as u, native};

use super::animator::{HipsId, LegsAnimator};
use super::hips::Hips;
use super::muscle::{MuscleSettings, MuscleV3};
use super::skeleton::{Bone, Skeleton};
use super::{LegsEnv, Quat, Vec3};

/// `HipsReference.HipsHubBackbone`
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HubBackbone {
    pub front_bone: Bone,
    dir: Vec3,
    sd_dir: Vec3,
    muscle: MuscleV3,
    pub bone: Bone,
    pub initial_local_rotation: Quat,
    pub keyframe_position: Vec3,
}

impl HubBackbone {
    /// `HipsHubBackbone(LegsAnimator, Transform)` with `frontBone` assigned; the muscle is a fresh
    /// `FMuscle_Vector3` (default settings).
    pub fn new(sk: &Skeleton, bone: Bone, front_bone: Bone) -> Self {
        let settings = MuscleSettings { acceleration: 10000.0, acceleration_limit: 5000.0, damping: 10.0, brake_power: 0.2 };
        let mut muscle = MuscleV3::new(settings);
        muscle.initialize(Vec3::ZERO);
        Self { front_bone, dir: Vec3::ZERO, sd_dir: Vec3::ZERO, muscle, bone, initial_local_rotation: sk.local_rotation(bone), keyframe_position: Vec3::ZERO }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.HipsHubBackbone.PreCalibrate()
    pub fn pre_calibrate(&self, sk: &mut Skeleton) {
        sk.set_local_rotation(self.bone, self.initial_local_rotation);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.HipsHubBackbone.Calibrate()
    pub fn calibrate(&mut self, position: Vec3) {
        self.keyframe_position = position;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.HipsHubBackbone.AnimateTargetDirection(Vector3)
    pub fn animate_target_direction(&mut self, elasticity: f32, dt: f32, to_hub: Vec3) -> Vec3 {
        if elasticity < 0.0001 {
            return to_hub;
        }
        if elasticity <= 0.1 {
            self.dir = rsf_unity::unity::vec::smooth_damp_v(self.dir, to_hub, &mut self.sd_dir, 0.001 + elasticity, 10_000_000.0, dt);
        } else {
            let m = self.muscle.update(dt, to_hub);
            self.dir = rsf_unity::unity::lerp_unclamped_v(to_hub, m, elasticity);
        }
        self.dir
    }
}

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsHubs_Init()
    pub fn hips_hubs_init(&mut self) {
        self.hips_hubs_using = false;
        self.hips_hubs = Vec::new();
        let base = self.base();
        for &bone in &self.cfg.extra_hips_hubs.clone() {
            // `new HipsReference()`: the field initializers (blend 1/0, default muscles).
            let muscle = MuscleSettings { acceleration: 10000.0, acceleration_limit: 5000.0, damping: 10.0, brake_power: 0.2 };
            let rot = MuscleSettings { acceleration: 5000.0, acceleration_limit: 1000.0, damping: 10.0, brake_power: 0.2 };
            self.hips_hubs.push(Hips::new(bone, 1.0, muscle, rot));
            let h = HipsId::Hub(self.hips_hubs.len() - 1);
            self.hips_initialize(h, bone, base);
            let setup = self.hips_setup.clone();
            self.hips_mut(h).copy_muscle_settings_from(&setup);
        }
        if !self.cfg.extra_hips_hubs.is_empty() {
            self.hips_hubs_using = true;
        }
        self.hips_prepare_legs(HipsId::Setup);
        for j in 0..self.hips_hubs.len() {
            self.hips_prepare_hub_bones(HipsId::Hub(j));
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsHubs_PreCalibrate()
    pub fn hips_hubs_pre_calibrate(&mut self) {
        if self.hips_hubs_using {
            for i in 0..self.hips_hubs.len() {
                self.hips_pre_calibrate(HipsId::Hub(i));
            }
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsHubs_CaptureAnimation()
    pub fn hips_hubs_capture_animation(&mut self) {
        if self.hips_hubs_using {
            for i in 0..self.hips_hubs.len() {
                self.hips_calibrate(HipsId::Hub(i));
            }
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsHubs_ApplyTransformations()
    pub fn hips_hubs_apply_transformations(&mut self, env: &dyn LegsEnv) {
        if !self.hips_hubs_using {
            return;
        }
        for i in 0..self.hips_hubs.len() {
            if self.cfg.hips_hubs_detailed {
                self.hips_hubs_apply_detailed(env, i);
            } else {
                self.hips_hubs_apply_basic(env, i);
            }
        }
    }

    /// `LegsAnimator.HipsHubs_ApplyBasic(HipsReference)` (`EHipsHubsHandling.FixDisconnected`).
    fn hips_hubs_apply_basic(&mut self, _env: &dyn LegsEnv, i: usize) {
        let bone = self.hips_hubs[i].bone;
        let blend = self.cfg.f.hips_hubs_blend;
        let p = self.sk.position(bone) + self.last_applied_hips_final_offset * blend;
        self.sk.set_position(bone, p);
        let q = u::mul(u::mul(self.last_applied_hips_final_rotation_offset, self.last_hips_rotation_offset_outside_info), self.sk.rotation(bone));
        let q = if blend > 0.999 { q } else { native::lerp(self.sk.rotation(bone), q, blend) };
        self.sk.set_rotation(bone, q);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsHubs_ApplyDetailed(HipsReference)
    fn hips_hubs_apply_detailed(&mut self, env: &dyn LegsEnv, i: usize) {
        let w = f64::from;
        let f = self.cfg.f;
        let h = HipsId::Hub(i);
        if f.hips_hubs_blend < 0.0001 {
            return;
        }
        let num = (w(f.hips_hubs_blend) * w(self.main_blend) * w(self.is_grounded_blend)) as f32;
        let num2 = rsf_unity::mathf::lerp_unclamped(1.0, f.stabilize_on_is_moving, self.is_moving_blend);
        let mut zero = Vec3::ZERO + self.hips_center_of_mass_stability(h, num2);
        let push = self.hips_glue_move_push(env, h) * f.push_hips_on_leg_move;
        let push = self.hips_smooth_push_offset(h, push, rsf_unity::mathf::lerp_unclamped(0.125, 0.025, f.push_reaction_speed));
        zero = zero + self.root_to_world_vec(push) * self.main_blend_plus_grounded;
        let stretch = self.hips_stretch_preventer_offset(h);
        zero = zero + stretch * self.main_blend_plus_grounded * f.hips_stretch_preventer * num2;
        zero = LegsAnimator::hips_animate_offset(zero);
        let dt = self.delta_time;
        let hub = &mut self.hips_hubs[i];
        hub.muscle.update(dt, zero);
        zero = hub.muscle.procedural_position + hub.extra_non_elastic_offset;
        hub.extra_non_elastic_offset = Vec3::ZERO;
        let mut zero2 = Vec3::ZERO;
        if self.hips_setup.last_hips_offset > 0.0 {
            zero2.y = (w(zero2.y) - w(self.hips_setup.last_hips_offset) * 0.1) as f32;
        }
        if self.hips_hubs[i].last_hips_offset < 0.0 {
            zero2.y = (w(zero2.y) + w(self.hips_hubs[i].last_hips_offset) * 0.1) as f32;
        }
        let readjust = self.hips_stretch_readjust(h);
        let bone = self.hips_hubs[i].bone;
        let v3_ = self.root_to_world_vec(zero + zero2 + readjust);
        let v4 = self.sk.position(bone) + v3_;
        self.sk.set_local_position(bone, self.hips_hubs[i].last_keyframe_local_position);
        let p = self.sk.position(bone) + self.root_to_world_vec(zero2);
        self.sk.set_position(bone, p);
        let rotation = self.sk.rotation(bone);
        let num3 = 1.0f32;
        let mut back_bones = self.hips_hubs[i].hub_back_bones.take();
        let list = back_bones.as_deref_mut().unwrap_or_default();
        let count = list.len();
        if num3 > 0.0 && count > 0 {
            let mut num4 = count as f32 - 1.0;
            if num4 == 0.0 {
                num4 = 1.0;
            }
            let mut num5 = 0.0f32;
            for k in (0..count).rev() {
                let bb = &mut list[k];
                let normalized = u::normalized_v(self.sk.position(bb.front_bone) - self.sk.position(bb.bone));
                let mut v5 = u::normalized_v(v4 - self.sk.position(bb.bone));
                let num7 = u::dot_v(normalized, v5);
                let mut num8 = 0.0f32;
                if num7 < 0.985 {
                    let mut v6 = self.to_root_local_vec(normalized);
                    let mut v7 = self.to_root_local_vec(v5);
                    v6.y = 0.0;
                    v7.y = 0.0;
                    let value = u::dot_v(u::normalized_v(v6), u::normalized_v(v7));
                    num8 = mathf::inverse_lerp_exact(0.985, 0.5, value);
                    v5 = rsf_unity::unity::native_vec::slerp_v(v5, normalized, num8);
                }
                v5 = bb.animate_target_direction(f.hub_back_bones_elasticity, dt, v5);
                let curve = env.u_curve(&self.cfg.hubs_back_bones_blend, num5 / num4);
                let t = (w(num3) * w(num) / w(num4) * w(curve) * (1.0 - w(num8))) as f32;
                let to = rsf_unity::unity::lerp_unclamped_v(normalized, v5, t);
                let q = native::from_to_rotation_q(normalized, to);
                let r = u::mul(q, self.sk.rotation(bb.bone));
                self.sk.set_rotation(bb.bone, r);
                num5 += 1.0;
            }
        }
        self.hips_hubs[i].hub_back_bones = back_bones;
        let q2 = native::inverse(self.hips_hubs[i].last_hips_rotation_offset_outside_info);
        let blended = rsf_unity::unity::slerp_unclamped(self.sk.rotation(bone), rotation, (0.75 * w(f.hips_hubs_blend)) as f32);
        self.sk.set_rotation(bone, u::mul(q2, blended));
        self.hips_hubs[i].last_hips_rotation_offset_outside_info = Quat::IDENTITY;
    }
}
