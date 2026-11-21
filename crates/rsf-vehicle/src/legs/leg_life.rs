//! `Leg` lifecycle as `LegsAnimator` methods taking the leg index: init, reset, calibration and
//! the per-frame entry points the animator's `Legs_*` loops call.

use rsf_unity::unity as u;

use super::animator::LegsAnimator;
use super::leg::{GlueAttachement, LegHelper};
use super::{Hit, LegsEnv, Vec3};

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.InitLegBasics(LegsAnimator,Int32,Leg)
    pub fn leg_init_basics(&mut self, i: usize) {
        self.legs[i].index = i;
        self.legs[i].leg_stretch_limit = 1.0;
        self.legs[i].blend_weight = 1.0;
        self.legs[i].internal_module_blend_weight = 1.0;
        self.leg_ensure_axes_normalization(i);
        let (s, m, e) = (self.legs[i].cfg.bone_start, self.legs[i].cfg.bone_mid, self.legs[i].cfg.bone_end);
        let helper = |a: &Self, bone| LegHelper { bone, init_position_root_space: a.to_root_local(a.sk.position(bone)), last_keyframe_root_pos: Vec3::ZERO };
        self.legs[i].thigh_h = helper(self, s);
        self.legs[i].lower_leg_h = helper(self, m);
        self.legs[i].ankle_h = helper(self, e);
        self.leg_gluing_init(i);
        self.leg_reset(i);
        self.leg_controll_init(i);
        self.leg_raycasting_init(i);
        self.leg_stability_init(i);
        self.leg_align_step_init(i);
        self.leg_refresh_has_opposite_leg(i);
        self.legs[i].ankle_aligned_on_ground_hit_world_pos = self.legs[i].final_ik_pos;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.EnsureAxesNormalization()
    fn leg_ensure_axes_normalization(&mut self, i: usize) {
        let c = &mut self.legs[i].cfg;
        c.ankle_right = u::normalized_v(c.ankle_right);
        c.ankle_up = u::normalized_v(c.ankle_up);
        c.ankle_forward = u::normalized_v(c.ankle_forward);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.GetOppositeLeg()
    pub fn leg_opposite(&self, i: usize) -> Option<usize> {
        let o = self.legs[i].cfg.opposite_leg_index;
        if o < 0 || o as usize >= self.legs.len() { None } else { Some(o as usize) }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.RefreshHasOppositeLeg()
    fn leg_refresh_has_opposite_leg(&mut self, i: usize) {
        self.legs[i].has_opposite_leg = self.leg_opposite(i).is_some();
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Stability_Init()
    fn leg_stability_init(&mut self, i: usize) {
        self.legs[i].initial_pos_in_root_space = self.to_root_local(self.sk.position(self.legs[i].cfg.bone_end));
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Reset()
    pub fn leg_reset(&mut self, i: usize) {
        let end = self.legs[i].cfg.bone_end;
        let (p, r) = (self.sk.position(end), self.sk.rotation(end));
        let root_local = self.to_root_local(p);
        let up = self.up;
        let leg = &mut self.legs[i];
        leg.source_ik_pos = p;
        leg.source_ik_rot = r;
        leg.final_ik_pos = p;
        leg.final_ik_rot = r;
        leg.previous_final_ik_pos = p;
        leg.previous_final_ik_rot = r;
        leg.previous_final_ik_pos_for_stability = p;
        leg.ankle_aligned_on_ground_hit_rotation = r;
        leg.a.last_appplied_align_rot = r;
        leg.a.last_target_align_rot = r;
        leg.ground_hit_root_space_pos = root_local;
        leg.source_ik_pos_unchanged_y = root_local;
        leg.leg_ground_hit = Hit { point: p, normal: up, collider: None };
        self.leg_glue_reset(i, true);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.LegLimbLength()
    pub fn leg_limb_length(&self, i: usize) -> f32 {
        let c = &self.legs[i].cfg;
        let (s, m, e) = (self.sk.position(c.bone_start), self.sk.position(c.bone_mid), self.sk.position(c.bone_end));
        (0.0 + f64::from(super::distance(s, m)) + f64::from(super::distance(e, m))) as f32
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Leg_UpdateParams()
    pub fn leg_update_params(&mut self, i: usize) {
        self.leg_ik_update_params(i);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.PreCalibrate()
    pub fn leg_pre_calibrate(&mut self, i: usize) {
        let mb = self.main_blend;
        let calibrate = self.cfg.calibrate;
        let leg = &mut self.legs[i];
        leg.blend_weight *= leg.internal_module_blend_weight;
        leg.final_bone_blend = leg.blend_weight * mb;
        if leg.final_bone_blend < 0.0001 {
            if !leg.g_was_disabled {
                leg.g_attached = false;
                self.leg_glue_handler_reset(i, false);
                let leg = &mut self.legs[i];
                leg.g_attachement = GlueAttachement::default();
                leg.g_was_disabled = true;
                leg.leg_ground_hit = Hit::default();
                leg.raycast_hitted = false;
            }
        } else if calibrate == super::config::Calibrate::Calibrate {
            leg.ik.pre_calibrate(&mut self.sk);
        } else if calibrate == super::config::Calibrate::FixedCalibrate {
            if !leg.was_fixed_calibrate_animation_captured {
                leg.ik.pre_calibrate(&mut self.sk);
                return;
            }
            self.sk.set_local_rotation(leg.cfg.bone_start, leg.animator_start_bone_loc_rot);
            self.sk.set_local_rotation(leg.cfg.bone_mid, leg.animator_mid_bone_loc_rot);
            self.sk.set_local_rotation(leg.cfg.bone_end, leg.animator_end_bone_loc_rot);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.CheckAnimatorPose()
    pub fn leg_check_animator_pose(&mut self, i: usize) {
        let c = self.legs[i].cfg.clone();
        let fixed = self.cfg.calibrate == super::config::Calibrate::FixedCalibrate;
        let (ps, pm, pe) = (self.sk.position(c.bone_start), self.sk.position(c.bone_mid), self.sk.position(c.bone_end));
        let (rs, rm, re) = (self.sk.local_rotation(c.bone_start), self.sk.local_rotation(c.bone_mid), self.sk.local_rotation(c.bone_end));
        let leg = &mut self.legs[i];
        leg.animator_start_bone_pos = ps;
        leg.animator_mid_bone_pos = pm;
        leg.animator_end_bone_pos = pe;
        if fixed {
            leg.was_fixed_calibrate_animation_captured = true;
            leg.animator_start_bone_loc_rot = rs;
            leg.animator_mid_bone_loc_rot = rm;
            leg.animator_end_bone_loc_rot = re;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.BeginLateUpdate()
    pub fn leg_begin_late_update(&mut self, env: &dyn LegsEnv, i: usize) {
        if self.legs[i].final_bone_blend < 0.0001 {
            return;
        }
        let leg = &mut self.legs[i];
        leg.g_custom_force_attach = false;
        leg.g_custom_force_not_detach = false;
        leg.g_custom_force_detach = false;
        leg.g_custom_force_not_attach = false;
        self.leg_ik_pre_update(env, i);
        let leg = &mut self.legs[i];
        leg.leg_stretch_limit = (f64::from(self.cfg.f.limit_leg_stretch) * f64::from(leg.cfg.leg_stretch_multiplier)) as f32;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.PreLateUpdate()
    pub fn leg_pre_late_update(&mut self, env: &mut dyn LegsEnv, i: usize) {
        let leg = &self.legs[i];
        if !leg.custom_overwriting_ik_pos && (!leg.g_was_disabled || !(leg.final_bone_blend < 0.0001)) {
            self.modules_leg_before_raycasting_update(i);
            self.leg_raycasting_pre_late_update(env, i);
            self.leg_controll_calibrate(env, i);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.LateUpdate()
    pub fn leg_late_update(&mut self, env: &mut dyn LegsEnv, i: usize) {
        if self.legs[i].final_bone_blend < 0.0001 || self.legs[i].custom_overwriting_ik_pos {
            return;
        }
        self.modules_leg_late_update(i);
        self.leg_align_step_check_align_state_pre(env, i);
        self.leg_align_step_validate_foot_rotation(env, i);
        self.leg_gluing_update(env, i);
        self.leg_gluing_apply_coords(env, i);
        self.leg_align_step_on_ground_align(env, i);
        self.leg_align_step_smooth_sudden_steps(env, i);
        self.leg_align_step_leg_elevation(env, i);
        self.leg_align_step_complete(i);
        self.leg_control_step_event_calcs(env, i);
        self.leg_extra_processing_apply(i);
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Controll_Init()
    fn leg_controll_init(&mut self, i: usize) {
        let c = &self.legs[i].cfg;
        let heel = self.sk.transform_vector(c.bone_end, c.ankle_to_heel);
        let v = self.to_root_local(self.sk.position(self.base()) + heel);
        let (tp, ap) = (self.sk.position(self.legs[i].thigh_h.bone), self.sk.position(self.legs[i].ankle_h.bone));
        let (t, a) = (self.to_root_local(tp), self.to_root_local(ap));
        let leg = &mut self.legs[i];
        leg.c_ankle_to_heel_root_space = v;
        leg.thigh_h.last_keyframe_root_pos = t;
        leg.ankle_h.last_keyframe_root_pos = a;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.TransformVectorAnkleWithAlignedRotation(Vector3)
    fn leg_transform_vector_ankle_with_aligned_rotation(&self, i: usize, offset: Vec3) -> Vec3 {
        let leg = &self.legs[i];
        u::rotate(leg.ankle_aligned_on_ground_hit_rotation, super::scale_v(offset, self.sk.lossy_scale(leg.cfg.bone_end)))
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.Controll_Calibrate()
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.LegHelper.Calibrate(Leg,Vector3)
    fn leg_controll_calibrate(&mut self, env: &dyn LegsEnv, i: usize) {
        let dys = self.dynamic_y_scale();
        let c = self.legs[i].cfg.clone();
        let src = self.legs[i].source_ik_pos_unchanged_y;
        let thigh = self.to_root_local(self.sk.position(self.legs[i].thigh_h.bone));
        let ankle = self.to_root_local(src);
        let v = self.leg_transform_vector_ankle_with_aligned_rotation(i, c.ankle_to_heel);
        let foot_end_w = src + self.leg_transform_vector_ankle_with_aligned_rotation(i, c.ankle_to_heel);
        let foot_end_r = self.to_root_local(foot_end_w);
        let flat = self.to_root_local_vec(v).y;
        let heel_w = src + v;
        let heel_r = self.to_root_local(heel_w);
        let hub_offset = self.hips(self.legs[i].parent_hub).last_hips_offset;
        let heel_vec = self.sk.transform_vector(c.bone_end, c.ankle_to_heel);
        let rotated = self.to_root_local(self.sk.position(self.base()) + heel_vec);
        let (mid_w, mid_r) = if self.cfg.flags.animate_feet {
            let t = c.foot_middle_position;
            (env.u_lerp_unclamped_v(foot_end_w, heel_w, t), env.u_lerp_unclamped_v(foot_end_r, heel_r, t))
        } else {
            (heel_w, heel_r)
        };
        let leg = &mut self.legs[i];
        leg.c_dynamic_y_scale = dys;
        leg.thigh_h.last_keyframe_root_pos = thigh;
        leg.ankle_h.last_keyframe_root_pos = ankle;
        leg.c_last_foot_end_world_pos = foot_end_w;
        leg.c_last_foot_end_root_space_pos = foot_end_r;
        leg.c_animated_ankle_flat_height = flat;
        leg.c_last_heel_world_pos = heel_w;
        leg.c_last_heel_root_space_pos = heel_r;
        leg.c_last_mid_ref_foot_world_pos = mid_w;
        leg.c_last_mid_ref_foot_root_space_pos = mid_r;
        leg.c_local_mid_foot_pos_vs_ground_hit = mid_r - leg.ground_hit_root_space_pos;
        leg.c_local_foot_elevate_in_animation = mid_r.y - hub_offset;
        leg.c_local_ankle_to_heel_rotated = rotated;
        leg.c_ankle_to_heel_world_height = u::magnitude(heel_vec);
    }
}
