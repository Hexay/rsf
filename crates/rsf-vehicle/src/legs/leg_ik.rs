//! `Leg.IK_*`: feeding the `FimpIK_Limb` its target and running it (the leg bone rotation writes).

use rsf_unity::unity::{self as u, native};

use super::animator::LegsAnimator;
use super::config::Calibrate;
use super::ik_limb::IkLimb;
use super::v3;

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.IK_Initialize(Boolean)
    pub fn leg_ik_initialize(&mut self, i: usize) {
        let c = self.legs[i].cfg.clone();
        let mut ik = IkLimb::set_bones(&self.sk, c.bone_start, c.bone_mid, c.bone_end);
        ik.init(&self.sk, self.base());
        ik.use_end_bone_mapping = false;
        ik.ik_weight = 1.0;
        ik.ik_position_weight = 1.0;
        ik.foot_rotation_weight = 1.0;
        ik.manual_hint_position_weight = 0.0;
        ik.feet_stretch_sensitivity = 0.9;
        ik.feet_fade_quicker = 1.1;
        ik.feet_stretch_limit = 0.8;
        ik.is_right = c.right_side;
        let p = self.sk.position(ik.bones[2].bone);
        let local = self.to_root_local(p);
        let leg = &mut self.legs[i];
        leg.final_ik_pos = p;
        leg.previous_final_ik_pos = p;
        leg.previous_final_ik_pos_for_stability = p;
        leg.previous_final_ik_pos_root_local = local;
        ik.ik_target_position = p;
        ik.ik_target_rotation = leg.final_ik_rot;
        leg.ik = ik;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.IK_PreUpdate()
    pub fn leg_ik_pre_update(&mut self, i: usize) {
        self.legs[i].ik.call_pre_calibrate = self.cfg.calibrate == Calibrate::Calibrate;
        let end_ik = self.sk.position(self.legs[i].ik.bones[2].bone);
        let end_rot = self.sk.rotation(self.legs[i].cfg.bone_end);
        if !self.grounded {
            if self.legs[i].was_grounded {
                self.legs[i].unground_local_ik_cache = self.to_root_local(self.legs[i].previous_final_ik_pos);
                self.legs[i].was_grounded = false;
            }
            let src = self.root_to_world(self.legs[i].unground_local_ik_cache);
            let src = rsf_unity::unity::lerp_v(src, end_ik, 1.0 - self.is_grounded_blend);
            self.legs[i].unground_local_ik_cache = self.to_root_local(src);
            self.legs[i].source_ik_pos = src;
        } else {
            let leg = &mut self.legs[i];
            leg.was_grounded = true;
            if !leg.overwritten_source_ik_pos {
                leg.source_ik_pos = end_ik;
            } else {
                leg.overwritten_source_ik_pos = false;
            }
        }
        let leg = &mut self.legs[i];
        leg.source_ik_rot = end_rot;
        leg.source_ik_pos_unchanged_y = leg.source_ik_pos;
        leg.final_ik_pos = leg.source_ik_pos;
        leg.final_ik_rot = leg.source_ik_rot;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.IK_PostUpdate()
    pub fn leg_ik_post_update(&mut self, i: usize) {
        let leg = &mut self.legs[i];
        let angle = leg.glue.anim.leg_adjustement_foot_angle_offset;
        if leg.custom_overwriting_ik_pos {
            leg.final_ik_pos = leg.custom_overwrite_pos;
            if leg.custom_overwriting_ik_rot {
                leg.ik.foot_rotation_weight = 1.0;
                leg.final_ik_rot = leg.custom_overwrite_rot;
            } else {
                leg.ik.foot_rotation_weight = 0.0;
            }
        } else if angle != 0.0 || leg.cfg.foot_pitch_offset != 0.0 {
            let axis = u::rotate(leg.source_ik_rot, leg.ik.bones[2].right);
            leg.final_ik_rot = u::mul(native::angle_axis(angle + leg.cfg.foot_pitch_offset, axis), leg.final_ik_rot);
        }
        let p = leg.final_ik_pos;
        if p.x.is_nan() || p.y.is_nan() || p.z.is_nan() {
            self.leg_reset(i);
            self.legs[i].final_ik_pos = self.root_to_world(self.legs[i].initial_pos_in_root_space);
            self.leg_gluing_init(i);
        }
        let leg = &mut self.legs[i];
        leg.previous_final_ik_pos_for_stability = leg.final_ik_pos;
        leg.ik.ik_target_position = leg.final_ik_pos;
        leg.ik.ik_target_rotation = leg.final_ik_rot;
        if leg.ik.ik_weight > 0.0 {
            if leg.leg_stretch_limit < 1.1 {
                leg.ik.apply_max_stretching_preprocessing(&self.sk, leg.leg_stretch_limit, 3.0);
            }
            self.leg_extra_ik_post_processing_apply(i);
            self.legs[i].ik.update(&mut self.sk);
        }
        let target = self.legs[i].ik.ik_target_position;
        let local = self.to_root_local(target);
        let leg = &mut self.legs[i];
        leg.previous_final_ik_pos = target;
        leg.previous_final_ik_pos_root_local = local;
        if self.cfg.flags.animate_feet {
            leg.previous_final_ik_rot = leg.ik.ik_target_rotation;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.IK_UpdateParamsBase()
    pub fn leg_ik_update_params_base(&mut self, i: usize) {
        let mb = self.main_blend;
        let leg = &mut self.legs[i];
        leg.ik.ik_weight = (f64::from(mb) * f64::from(leg.cfg.leg_blend_weight) * f64::from(leg.internal_module_blend_weight)) as f32;
        leg.blend_weight = leg.ik.ik_weight;
        leg.ik.inverse_hint = leg.cfg.inverse_hint;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.IK_UpdateParams()
    pub fn leg_ik_update_params(&mut self, i: usize) {
        self.leg_ik_update_params_base(i);
        let mode = self.cfg.ik_hint_mode;
        let leg = &mut self.legs[i];
        let s = f64::from(leg.cfg.feet_sensitivity);
        leg.ik.auto_hint_mode = mode;
        leg.ik.feet_stretch_sensitivity = (0.7 + 0.6 * s) as f32;
        leg.ik.feet_fade_quicker = (0.95 + 0.35 * s) as f32;
        leg.ik.feet_stretch_limit = (0.8 + 0.2 * s) as f32;
        leg.ik.disable_feet = !leg.cfg.use_feet;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.ExtraProcessingApply()
    pub fn leg_extra_processing_apply(&mut self, i: usize) {
        let leg = &self.legs[i];
        let y = leg.glue.anim.leg_adjustement_y_offset;
        if y != 0.0 {
            let k = (f64::from(y) * f64::from(leg.cfg.leg_raise_multiplier) * f64::from(leg.glue_target_blend)) as f32;
            let off = self.root_to_world_vec(v3(0.0, k, 0.0));
            self.legs[i].final_ik_pos = self.legs[i].final_ik_pos + off;
        }
        // TODO(exact): PostCalculate_LimitFootYaw when AnimateFeet (off on the horse).
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.ExtraIKPostProcessingApply()
    fn leg_extra_ik_post_processing_apply(&mut self, i: usize) {
        if self.step_points_overlap_radius > 0.0 {
            self.leg_post_calculate_feet_overlap_radius(i);
        }
        if self.cfg.f.feet_y_offset != 0.0 {
            self.leg_post_calculate_feet_y_offset(i);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.PostCalculate_FeetOverlapRadius()
    fn leg_post_calculate_feet_overlap_radius(&mut self, i: usize) {
        use rsf_unity::unity::{vector2 as u2, Vec2};
        let num = self.step_points_overlap_radius * self.legs[i].cfg.glue_threshold_multiplier;
        let vector = self.to_root_local(self.legs[i].ik.ik_target_position);
        for j in (0..self.legs.len()).filter(|&j| j != i) {
            let vector2 = self.to_root_local(self.legs[j].ik.ik_target_position);
            let vector3 = u2::sub2(Vec2 { x: vector2.x, y: vector2.z }, Vec2 { x: vector.x, y: vector.z });
            let magnitude = u2::magnitude2(vector3);
            if magnitude < num {
                let vector4 = u2::scale2(u2::scale2(u2::neg2(vector3), num - magnitude), 2.0);
                let d = self.root_to_world_vec(v3(vector4.x, 0.0, vector4.y));
                let ik = &mut self.legs[i].ik;
                ik.ik_target_position = u::add_v(ik.ik_target_position, d);
            }
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.PostCalculate_FeetYOffset()
    fn leg_post_calculate_feet_y_offset(&mut self, i: usize) {
        let leg = &self.legs[i];
        let k = (f64::from(self.cfg.f.feet_y_offset) * f64::from(self.scale) * f64::from(leg.a.aligning_helper_blend)) as f32;
        let d = u::rotate(leg.final_ik_rot, u::scale_v(self.sk.up(leg.ik.bones[2].bone), k));
        let ik = &mut self.legs[i].ik;
        ik.ik_target_position = u::add_v(ik.ik_target_position, d);
    }
}
