//! `Leg.AlignStep_LegElevation` / `AlignStep_SmoothSuddenSteps` and the step event bookkeeping
//! `AlignStep_OnGroundAlign` triggers.

use rsf_unity::mathf;

use super::animator::LegsAnimator;
use super::{LegsEnv, v3};

/// `Adj_A_ElevateLerpSpeedStart` / `Adj_A_ElevateLerpSpeedAfter` / `Adj_A_ElevateSpeedupMargin`
const ELEVATE_LERP_SPEED_START: f32 = 8.0;
const ELEVATE_LERP_SPEED_AFTER: f32 = 5.0;
const ELEVATE_SPEEDUP_MARGIN: f32 = 0.014;

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.AlignStep_LegElevation()
    pub fn leg_align_step_leg_elevation(&mut self, i: usize) {
        let w = f64::from;
        let f = self.cfg.f;
        if f.leg_elevate_blend < 0.001 {
            return;
        }
        if self.legs[i].no_raycast_skip_feet_calcs {
            self.legs[i].a.last_elevation = super::Vec3::ZERO;
            return;
        }
        let sr = self.scale_reference();
        let dt = self.delta_time;
        let hub_step = self.hips(self.legs[i].parent_hub).step_height_adjust_offset;
        let leg = &mut self.legs[i];
        let a = &mut leg.a;
        let gy = leg.ground_hit_root_space_pos.y;
        let num = (w(gy) - w(a.last_sudden_smooth_y_offset) - w(hub_step)) as f32;
        let num2 = (w(f.animation_floor_level) * w(sr)) as f32;
        let mut elev = leg.c_local_foot_elevate_in_animation;
        if elev > num2 && w(num) > 0.001 * w(sr) + w(num2) + 0.1 {
            elev -= num2;
            let mut num3 = elev;
            let num4 = elev - num;
            let num5 = (w(sr) * 0.015) as f32;
            let num6 = (w(sr) * 0.35) as f32;
            let value = mathf::clamp01(num4 / num6);
            if num4 > num5 {
                num3 *= 1.0 - value;
                if a.aligning_for < 0.0 {
                    a.aligning_for = dt;
                }
                if a.aligning_for < 0.3 {
                    a.aligning_for += dt;
                } else {
                    a.aligning_for = 0.3;
                }
            } else if a.aligning_for > 0.0 {
                a.aligning_for -= dt;
            } else {
                a.aligning_for = 0.0;
            }
            let mut num7 = num3;
            let num8 = (w(sr) * w(rsf_unity::mathf::lerp_unclamped(0.1, 0.9, f.leg_elevate_height_limit))) as f32;
            if num7 > num8 {
                num7 = num8;
            }
            if gy > 0.0 {
                let num9 = (w(sr) * 0.2) as f32;
                if num9 > 0.0 {
                    let num10 = gy / num9;
                    if num10 > 0.8 {
                        num7 = rsf_unity::mathf::lerp_unclamped(num7, 0.0, mathf::inverse_lerp_exact(0.8, 1.1, num10));
                    }
                }
            }
            let speed = if w((num7 - a.last_elevate_h).abs()) > w(sr) * w(ELEVATE_SPEEDUP_MARGIN) { ELEVATE_LERP_SPEED_AFTER } else { ELEVATE_LERP_SPEED_START };
            a.last_elevate_h = mathf::lerp_exact(a.last_elevate_h, num7, dt * speed);
            if a.last_elevate_h < 0.0 {
                a.last_elevate_h = 0.0;
            }
        } else {
            a.last_elevate_h = rsf_unity::mathf::smooth_damp(a.last_elevate_h, 0.0, &mut a.sd_elev, 0.02, 100_000.0, dt);
        }
        let y = (w(a.last_elevate_h) * w(f.leg_elevate_blend) * w(a.aligning_blend_by_gluing)) as f32;
        let elevation = self.root_to_world_vec(v3(0.0, y, 0.0));
        let leg = &mut self.legs[i];
        leg.a.last_elevation = elevation;
        leg.final_ik_pos = leg.final_ik_pos + elevation;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Leg.AlignStep_SmoothSuddenSteps()
    pub fn leg_align_step_smooth_sudden_steps(&mut self, i: usize) {
        let w = f64::from;
        let f = self.cfg.f;
        let sss = f.smooth_sudden_steps;
        if sss < 0.0001 {
            return;
        }
        if self.legs[i].no_raycast_skip_feet_calcs || self.legs[i].g_attached {
            let a = &mut self.legs[i].a;
            a.was_aligning_frame_back = a.was_aligning;
            a.was_smoothing = false;
            return;
        }
        let sr = self.scale_reference();
        let leg = self.legs[i].clone();
        let mut a = leg.a;
        if a.was_aligning || a.was_aligning_frame_back {
            if !a.was_aligning {
                a.previous_relevant_ankle_pos = leg.previous_ankle_aligned_on_ground_hit_world_pos;
            }
            let v = self.to_root_local(leg.ankle_aligned_on_ground_hit_world_pos);
            let from = if !a.was_smoothing { a.previous_relevant_ankle_pos } else { leg.previous_ankle_aligned_on_ground_hit_world_pos };
            let fd = (self.to_root_local(from).y - v.y).abs();
            let num = (w(sr) * 0.006) as f32;
            let slope = leg.raycast_slope_angle;
            if (slope < 17.0 || slope > 80.0 || self.cfg.spherecast) && fd > num {
                let mut num2 = (w(fd) / (w(sr) * 0.275)) as f32;
                if num2 > 1.0 {
                    num2 = 1.0;
                }
                if num2 > rsf_unity::mathf::lerp_unclamped(0.25, 0.1, sss) {
                    let mut num3 = rsf_unity::mathf::lerp_unclamped(0.3, 0.1, sss);
                    if a.last_sudden_smoothing_diff == 0.0 || a.sudden_smoothing < num2 {
                        a.last_sudden_smoothing_diff = fd;
                        a.last_align_root_space_pos = self.to_root_local(leg.previous_ankle_aligned_on_ground_hit_world_pos);
                        num3 *= 0.7;
                    } else if sss < 0.5 {
                        let t = rsf_unity::mathf::lerp_unclamped(0.5, 0.0, sss);
                        a.last_sudden_smoothing_diff = rsf_unity::mathf::lerp_unclamped(a.last_sudden_smoothing_diff, fd, t);
                    }
                    a.sudden_smoothing += mathf::clamp01((w(a.last_sudden_smoothing_diff) / (w(sr) * w(num3))) as f32);
                    let num4 = (0.85 + w(sss) * 0.165) as f32;
                    if a.sudden_smoothing > num4 {
                        a.sudden_smoothing = num4;
                    }
                }
            }
        }
        let mut final_ik_pos = leg.final_ik_pos;
        if a.sudden_smoothing > 0.0 {
            let mut v2 = self.to_root_local(final_ik_pos);
            a.last_sudden_smooth_y_offset = v2.y;
            a.sudden_smoothing = (w(a.sudden_smoothing) - w(self.delta_time) * w(rsf_unity::mathf::lerp_unclamped(60.0, 7.5, sss))) as f32;
            v2.y = mathf::lerp_exact(v2.y, a.last_align_root_space_pos.y, a.sudden_smoothing);
            a.last_sudden_smooth_y_offset = v2.y - a.last_sudden_smooth_y_offset;
            a.last_smooth_targeted_pos_local = v2;
            a.smoothed_ik_pos = self.root_to_world(v2);
            final_ik_pos = a.smoothed_ik_pos;
            if a.sudden_smoothing < 0.0 {
                a.sudden_smoothing = 0.0;
            }
            a.was_smoothing = true;
        } else {
            a.last_sudden_smooth_y_offset = 0.0;
            a.was_smoothing = false;
        }
        self.legs[i].a = a;
        self.legs[i].final_ik_pos = final_ik_pos;
    }

    /// `Leg.SendStepEvent(float, EStepType)`: the step bookkeeping; `Events_OnStep` reaches no
    /// listener on the horse (`Event_OnStep` has no persistent calls, `StepInfoReceiver` null).
    pub fn leg_send_step_event(&mut self, env: &dyn LegsEnv, i: usize) {
        if self.legs[i].step_sent {
            return;
        }
        let moving = self.moving;
        self.legs[i].step_sent = true;
        self.legs[i].step_sent_at = env.unscaled_time();
        if self.legs[i].has_opposite_leg {
            self.legs[i].opposite_leg_stepped = true;
            if let Some(o) = self.leg_opposite(i) {
                self.legs[o].opposite_leg_stepped = !moving;
            }
        }
    }
}
