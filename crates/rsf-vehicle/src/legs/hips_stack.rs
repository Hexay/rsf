//! `LegsAnimator.Hips_*`: body height adjust, stability and the hips write (impulses: `hips_impulse`; Hips is the
//! horse's `Horse_RootBone`; LegsAnimator.cs:6286 `Hips.position = _LastAppliedHipsFinalPosition`).

use rsf_unity::unity::{self as u, native};

use super::animator::{HipsId, LegsAnimator};
use super::config::Calibrate;
use super::{LegsEnv, Quat, Vec3};

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_Calc_BodyAdjust()
    pub fn hips_calc_body_adjust(&mut self, env: &dyn LegsEnv) {
        if self.cfg.f.hips_height_step_blend <= 0.0 {
            return;
        }
        let num = self.hips_body_adjust(env, HipsId::Setup);
        let mut vector = Vec3::ZERO;
        if num != 0.0 && !num.is_nan() {
            vector = self.up * num;
            let p = self.sk.position(self.cfg.hips) + vector;
            self.sk.set_position(self.cfg.hips, p);
        }
        if !self.hips_hubs_using || self.cfg.f.hips_hubs_blend < 0.0001 {
            return;
        }
        for i in 0..self.hips_hubs.len() {
            let bone = self.hips_hubs[i].bone;
            self.hips_hubs[i].pre_hips_adjust_position = self.sk.position(bone);
            let num2 = self.hips_body_adjust(env, HipsId::Hub(i));
            if num2 != 0.0 && !num2.is_nan() {
                let v2 = self.up * num2 - vector;
                let p = self.sk.position(bone) + v2;
                self.sk.set_position(bone, p);
            }
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_PreCalibrate()
    pub fn hips_pre_calibrate_all(&mut self) {
        self.update_hips_adjustements = true;
        self.hips_pre_calibrate(HipsId::Setup);
        if self.cfg.calibrate != Calibrate::None
            && let Some(spine) = self.cfg.spine_bone
        {
            let (b, q) = *self.spine_calibrate.get_or_insert((spine, self.sk.local_rotation(spine)));
            self.sk.set_local_rotation(b, q);
            if let Some(chest) = self.cfg.chest_bone {
                let (b, q) = *self.chest_calibrate.get_or_insert((chest, self.sk.local_rotation(chest)));
                self.sk.set_local_rotation(b, q);
            }
        }
        self.hips_calc_pre_refresh_variables();
        self.hips_hubs_pre_calibrate();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_Calc_PreRefreshVariables()
    fn hips_calc_pre_refresh_variables(&mut self) {
        self.hips_stability_local_offset = Vec3::ZERO;
        self.hips_modules_extra_rot_offset = Vec3::ZERO;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_Calc_Elasticity()
    pub fn hips_calc_elasticity(&mut self, env: &dyn LegsEnv) {
        let blend = self.hips_setup.elasticity_blend;
        if blend > 0.0 {
            let mut v = self.hips_setup.muscle.update(self.delta_time, self.hips_stability_local_offset);
            if v.y > 0.0 {
                v.y *= 1.0 - self.cfg.f.impulses_damp_up_pushes;
            }
            self.hips_final_stability_offset = if blend < 1.0 { env.u_lerp_unclamped_v(self.hips_stability_local_offset, v, blend) } else { v };
        } else {
            self.hips_final_stability_offset = self.hips_stability_local_offset;
        }
        self.hips_final_stability_offset = self.root_to_world_vec(self.hips_final_stability_offset);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Initialize_Stability()
    pub fn initialize_stability(&mut self) {
        self.hips_rotation_muscle = super::muscle::Eulers::default();
        self.hips_rotation_muscle.initialize(Vec3::ZERO);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_Calc_Stabilize()
    pub fn hips_calc_stabilize(&mut self, env: &dyn LegsEnv) {
        let f = self.cfg.f;
        let mbpg = self.main_blend_plus_grounded;
        let num = env.u_lerp_unclamped(1.0, f.stabilize_on_is_moving, self.is_moving_blend);
        self.hips_center_of_mass_stability(env, HipsId::Setup, num);
        let mut push_duration = 0.0;
        if f.push_reaction_speed < 1.0 {
            push_duration = env.u_lerp_unclamped(0.125, 0.025, f.push_reaction_speed);
        }
        let push = self.hips_glue_move_push(env, HipsId::Setup);
        let vector = self.hips_smooth_push_offset(env, HipsId::Setup, push, push_duration);
        if f.hips_stretch_preventer > 0.0 {
            let v2 = self.hips_stretch_preventer_offset(env, HipsId::Setup);
            self.hips_stability_local_offset = self.hips_stability_local_offset + v2 * mbpg * f.hips_stretch_preventer * num;
        }
        if self.motion.advanced || self.motion.axis.x > 0.0 {
            self.hips_stability_local_offset = self.hips_stability_local_offset + self.motion.calculate_inversed_influence(&self.sk);
        }
        self.hips_stability_local_offset = self.hips_stability_local_offset + self.hips_setup.stability_local_adjustement;
        self.hips_stability_local_offset = self.hips_stability_local_offset + vector * f.push_hips_on_leg_move;
        if !u::eq_v(self.cfg.extra_pelvis_offset, Vec3::ZERO) && self.is_grounded_blend > 0.0 {
            let p = self.sk.position(self.cfg.hips) + self.root_to_world_vec(self.cfg.extra_pelvis_offset * mbpg);
            self.sk.set_position(self.cfg.hips, p);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_PreLateUpdate()
    pub fn hips_pre_late_update(&mut self) {
        if self.update_hips_adjustements {
            self.hips_calibrate(HipsId::Setup);
            self.hips_hubs_capture_animation();
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_LateUpdate()
    pub fn hips_late_update(&mut self, env: &dyn LegsEnv) {
        if self.update_hips_adjustements {
            self.hips_calc_body_adjust(env);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_PostLateUpdate()
    pub fn hips_post_late_update(&mut self, env: &dyn LegsEnv) {
        if self.update_hips_adjustements {
            self.hips_calc_stabilize(env);
            self.hips_calc_update_impulses(env);
            self.hips_calc_apply_impulses_inherit();
            self.hips_calc_elasticity(env);
            self.hips_calc_apply();
            self.hips_calc_apply_impulses();
            self.hips_apply_transformations(env);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_Calc_Apply()
    fn hips_calc_apply(&mut self) {
        self.last_applied_hips_final_offset = Vec3::ZERO;
        self.last_applied_hips_final_rotation_offset = Quat::IDENTITY;
        self.last_applied_hips_final_position = self.sk.position(self.cfg.hips);
        self.last_applied_hips_stability_offset = self.hips_final_stability_offset * self.main_blend_plus_grounded * self.hips_adjusting_blend();
        self.last_applied_hips_final_position = self.last_applied_hips_final_position + self.last_applied_hips_stability_offset;
        self.last_applied_hips_final_position = self.last_applied_hips_final_position + self.hips_modules_extra_w_offset;
        self.hips_modules_extra_w_offset = Vec3::ZERO;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_ApplyTransformations()
    fn hips_apply_transformations(&mut self, env: &dyn LegsEnv) {
        let nan = |v: Vec3| v.x.is_nan() || v.y.is_nan() || v.z.is_nan();
        if nan(self.last_applied_hips_final_position) {
            self.last_applied_hips_final_position = self.root_to_world(self.hips_setup.init_hips_position_root_space);
            if nan(self.last_applied_hips_final_position) {
                self.last_applied_hips_final_position = Vec3::ZERO;
            }
        }
        let hips = self.cfg.hips;
        let r = self.hips_modules_extra_rot_offset;
        if !u::eq_v(r, Vec3::ZERO) {
            let num = (f64::from(self.main_blend) * f64::from(self.cfg.f.impulses_power_multiplier)) as f32;
            let base = self.base();
            let mut q = Quat::IDENTITY;
            if r.z != 0.0 {
                q = u::mul(q, native::angle_axis(r.z * num, self.sk.right(base)));
            }
            if r.x != 0.0 {
                q = u::mul(q, native::angle_axis(r.x * num, self.sk.forward(base)));
            }
            if r.y != 0.0 {
                q = u::mul(q, native::angle_axis(r.y * num, self.sk.up(base)));
            }
            self.last_applied_hips_final_rotation_offset = q;
            let rotation = u::mul(q, self.sk.rotation(hips));
            // TODO(exact): Transform.SetPositionAndRotation is one native write; set as two here.
            self.sk.set_position(hips, self.last_applied_hips_final_position);
            self.sk.set_rotation(hips, rotation);
        } else {
            self.sk.set_position(hips, self.last_applied_hips_final_position);
        }
        self.last_applied_hips_final_offset = self.last_applied_hips_final_position - self.hips_setup.last_keyframe_position;
        self.hips_hubs_apply_transformations(env);
        self.last_hips_rotation_offset_outside_info = Quat::IDENTITY;
    }
}
