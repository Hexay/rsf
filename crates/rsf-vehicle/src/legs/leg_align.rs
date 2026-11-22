//! `Leg.AlignStep_*`: snapping the ankle onto its ground hit and the foot rotation; elevation and
//! sudden-step smoothing are in `leg_elevate`.

use rsf_unity::mathf;
use rsf_unity::unity::native;

use super::animator::LegsAnimator;
use super::{LegsEnv, Quat, Vec3};

/// The `A_*` fields of a `Leg`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AlignState {
    pub previous_relevant_ankle_pos: Vec3,
    pub last_appplied_align_pos: Vec3,
    pub last_appplied_align_pos_local: Vec3,
    pub pre_ik_pos_for_gluing: Vec3,
    pub last_appplied_align_rot: Quat,
    pub last_target_align_rot: Quat,
    pub was_full_align: bool,
    pub aligning_blend_by_gluing: f32,
    pub last_elevation: Vec3,
    pub last_elevate_h: f32,
    pub sd_elev: f32,
    pub aligning_for: f32,
    pub last_align_root_space_pos: Vec3,
    pub last_smooth_targeted_pos_local: Vec3,
    pub last_sudden_smooth_y_offset: f32,
    pub sudden_smoothing: f32,
    pub last_sudden_smoothing_diff: f32,
    pub was_smoothing: bool,
    pub was_aligning_frame_back: bool,
    pub smoothed_ik_pos: Vec3,
    pub pre_was_aligning: bool,
    pub pre_was_aligning_near_ground: bool,
    pub was_aligning: bool,
    pub aligning_helper_blend: f32,
    pub last_align_height_diff: f32,
    pub last_align_height_compare_value: f32,
}

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.AlignStep_Init()
    pub fn leg_align_step_init(&mut self, i: usize) {
        let r = self.sk.rotation(self.legs[i].cfg.bone_end);
        let leg = &mut self.legs[i];
        leg.a.pre_was_aligning = false;
        leg.a.pre_was_aligning_near_ground = false;
        leg.a.was_aligning = false;
        leg.a.aligning_helper_blend = 0.0;
        leg.a.last_target_align_rot = r;
        leg.a.last_appplied_align_rot = r;
        leg.a.pre_ik_pos_for_gluing = leg.final_ik_pos;
        leg.a.aligning_blend_by_gluing = 1.0;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.AlignStep_CheckAlignStatePre()
    pub fn leg_align_step_check_align_state_pre(&mut self, i: usize) {
        let w = f64::from;
        let sr = self.scale_reference();
        let f = self.cfg.f;
        let hub_step = self.hips(self.legs[i].parent_hub).step_height_adjust_offset;
        let applied = self.root_to_world(self.legs[i].a.last_appplied_align_pos_local);
        let leg = &mut self.legs[i];
        leg.a.pre_ik_pos_for_gluing = leg.final_ik_pos;
        if leg.no_raycast_skip_feet_calcs {
            return;
        }
        let mut flag = false;
        leg.a.pre_was_aligning_near_ground = false;
        if leg.raycast_hitted {
            let step = if !(hub_step < 0.0) { 0.0 } else { (w(hub_step) * -0.03) as f32 };
            leg.a.last_align_height_diff = leg.c_local_mid_foot_pos_vs_ground_hit.y;
            leg.a.last_align_height_compare_value = (w(sr) * (0.002 + w(f.animation_floor_level)) + w(step)) as f32;
            let (diff, cmp) = (leg.a.last_align_height_diff, leg.a.last_align_height_compare_value);
            if f.foot_align_rapidity > 0.9999 {
                if diff <= cmp {
                    flag = true;
                    leg.a.pre_was_aligning_near_ground = true;
                }
            } else if w(diff) <= w(cmp) + w(sr) * (0.04 + (1.0 - w(f.foot_align_rapidity)) * 0.04) {
                leg.a.pre_was_aligning_near_ground = true;
                if diff <= cmp {
                    flag = true;
                }
            }
        } else {
            leg.a.last_align_height_diff = 100.0;
        }
        leg.a.pre_was_aligning = flag;
        if flag {
            let v = leg.ankle_aligned_on_ground_hit_world_pos;
            leg.final_ik_pos = if leg.a.aligning_helper_blend > 0.99 { v } else { rsf_unity::unity::lerp_v(leg.final_ik_pos, v, leg.a.aligning_helper_blend * 8.0) };
            leg.a.pre_ik_pos_for_gluing = v;
        } else if leg.a.aligning_helper_blend > 0.01 {
            leg.final_ik_pos = rsf_unity::unity::lerp_v(leg.final_ik_pos, applied, leg.a.aligning_helper_blend);
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.AlignStep_ValidateFootRotation()
    pub fn leg_align_step_validate_foot_rotation(&mut self, i: usize) {
        let w = f64::from;
        if !self.cfg.flags.animate_feet || self.legs[i].no_raycast_skip_feet_calcs {
            return;
        }
        let f = self.cfg.f;
        let sr = self.scale_reference();
        let dt = self.delta_time;
        let leg = &mut self.legs[i];
        let a = &mut leg.a;
        if a.pre_was_aligning_near_ground {
            let num = f.foot_rotation_blend * a.aligning_helper_blend;
            if a.last_elevate_h < 0.02 {
                a.last_target_align_rot = if num >= 1.0 { leg.ankle_aligned_on_ground_hit_rotation } else { rsf_unity::unity::lerp_unclamped(leg.final_ik_rot, leg.ankle_aligned_on_ground_hit_rotation, num) };
            } else {
                let num2 = (w(a.last_elevate_h) / (w(sr) * 0.15)) as f32;
                if a.last_elevate_h > 1.0 {
                    a.last_elevate_h = 1.0;
                }
                a.last_target_align_rot = rsf_unity::unity::lerp_unclamped(leg.ankle_aligned_on_ground_hit_rotation, leg.final_ik_rot, num2 * num);
            }
        } else if a.aligning_helper_blend < 0.001 {
            a.last_target_align_rot = leg.final_ik_rot;
        } else {
            a.last_target_align_rot = native::lerp(leg.final_ik_rot, a.last_target_align_rot, a.aligning_helper_blend);
        }
        if f.foot_align_rapidity >= 1.0 {
            a.last_appplied_align_rot = a.last_target_align_rot;
        } else {
            let t = (w(dt) * (8.0 + w(f.foot_align_rapidity) * 26.0)) as f32;
            a.last_appplied_align_rot = native::lerp(a.last_appplied_align_rot, a.last_target_align_rot, t);
        }
        leg.final_ik_rot = a.last_appplied_align_rot;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.AlignStep_OnGroundAlign()
    pub fn leg_align_step_on_ground_align(&mut self, env: &mut dyn LegsEnv, i: usize) {
        let f = self.cfg.f;
        let dt = self.delta_time;
        let use_gluing = self.cfg.flags.use_gluing;
        let full = 1.0 - f.event_execute_sooner;
        if self.legs[i].no_raycast_skip_feet_calcs {
            let mut send = false;
            let a = &mut self.legs[i].a;
            a.was_aligning = a.pre_was_aligning;
            if a.pre_was_aligning {
                if a.aligning_helper_blend < 0.05 {
                    a.aligning_helper_blend = 0.05;
                }
                a.aligning_helper_blend = mathf::move_towards(a.aligning_helper_blend, 1.0, dt * 8.0);
                if !a.was_full_align && a.aligning_helper_blend >= full {
                    a.was_full_align = true;
                    send = !use_gluing;
                }
            } else {
                if a.aligning_helper_blend > 0.5 {
                    a.aligning_helper_blend = 0.5;
                }
                a.aligning_helper_blend = mathf::move_towards(a.aligning_helper_blend, 0.0, dt * 14.0);
            }
            if send {
                self.leg_send_step_event(env, i);
            }
            let a = &mut self.legs[i].a;
            if a.aligning_helper_blend < 0.65 {
                a.was_full_align = false;
            }
            return;
        }
        let glue_anim = self.legs[i].glue.glue_animation_blend;
        let leg = &mut self.legs[i];
        leg.a.aligning_blend_by_gluing = 1.0;
        if use_gluing {
            leg.a.aligning_blend_by_gluing = 1.0 - leg.glue_target_blend * glue_anim;
        }
        let mut send = false;
        if leg.a.pre_was_aligning {
            if leg.a.was_aligning {
                leg.a.previous_relevant_ankle_pos = leg.previous_ankle_aligned_on_ground_hit_world_pos;
            }
            let num = leg.a.aligning_blend_by_gluing * leg.a.aligning_helper_blend;
            leg.final_ik_pos = if num >= 1.0 { leg.ankle_aligned_on_ground_hit_world_pos } else { rsf_unity::unity::lerp_unclamped_v(leg.final_ik_pos, leg.ankle_aligned_on_ground_hit_world_pos, num) };
            if leg.a.aligning_helper_blend < 0.05 {
                leg.a.aligning_helper_blend = 0.05;
            }
            leg.a.aligning_helper_blend = mathf::move_towards(leg.a.aligning_helper_blend, 1.0, dt * 8.0);
            if !leg.a.was_full_align && leg.a.aligning_helper_blend >= full {
                leg.a.was_full_align = true;
                send = !use_gluing;
            }
        }
        if send {
            self.leg_send_step_event(env, i);
        }
        let local = self.to_root_local(self.legs[i].final_ik_pos);
        let leg = &mut self.legs[i];
        if leg.a.pre_was_aligning {
            leg.a.last_appplied_align_pos_local = local;
        } else {
            leg.a.previous_relevant_ankle_pos = leg.source_ik_pos_unchanged_y;
            if leg.a.aligning_helper_blend > 0.75 {
                leg.a.aligning_helper_blend = 0.75;
            }
            leg.a.aligning_helper_blend = mathf::move_towards(leg.a.aligning_helper_blend, 0.0, dt * 18.0);
        }
        if leg.a.aligning_helper_blend < 0.6 {
            leg.a.was_full_align = false;
        }
        leg.a.last_appplied_align_pos = leg.final_ik_pos;
        leg.a.was_aligning = leg.a.pre_was_aligning;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.AlignStep_Complete()
    pub fn leg_align_step_complete(&mut self, i: usize) {
        let a = &mut self.legs[i].a;
        a.was_aligning_frame_back = a.was_aligning;
    }
}
