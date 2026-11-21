//! `HipsReference` offsets: center-of-mass stability, stretch preventer, glue push and the body
//! height adjust (`Calculate*`, `AnimateStepAdjustTo`, `SmoothPushOffset`).

use rsf_unity::mathf;
use rsf_unity::unity as u;

use super::animator::{HipsId, LegsAnimator};
use super::{LegsEnv, Vec3, v3};

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.CalculateCenterOfMassStability(Single)
    pub fn hips_center_of_mass_stability(&mut self, env: &dyn LegsEnv, h: HipsId, stabilizing_multiplier: f32) -> Vec3 {
        let w = f64::from;
        let f = self.cfg.f;
        if !(f.stabilize_center_of_mass > 0.0) {
            self.hips_mut(h).stability_local_adjustement = Vec3::ZERO;
            return Vec3::ZERO;
        }
        let hips = self.hips(h);
        let mut v = Vec3::ZERO;
        let num = hips.child_legs.len() as f32;
        let stable = f.animation_is_stable_pose;
        let k = (w(stabilizing_multiplier) * w(f.stabilize_center_of_mass)) as f32;
        let rest = |leg: &super::leg::Leg| {
            let mut init = leg.initial_pos_in_root_space;
            init.y += hips.last_hips_offset;
            if stable >= 1.0 {
                leg.ankle_h.last_keyframe_root_pos
            } else if stable <= 0.0 {
                init
            } else {
                env.u_lerp_unclamped_v(init, leg.ankle_h.last_keyframe_root_pos, stable)
            }
        };
        if !self.cfg.stability_universal {
            for &i in &hips.child_legs {
                let leg = &self.legs[i];
                let v2 = self.sk.transform_vector(leg.ankle_h.bone, leg.cfg.ankle_to_feet_end * 0.6);
                let v3_ = self.to_root_local(leg.previous_final_ik_pos_for_stability + v2);
                let mut v5 = v3_ - rest(leg);
                v5.y *= 0.25;
                v = v + v5 * leg.blend_weight * 0.5 * k;
            }
            v.y /= num;
        } else {
            let last = hips.last_root_local_pos;
            for &i in &hips.child_legs {
                let leg = &self.legs[i];
                let v7 = last - rest(leg);
                let v9 = last - self.to_root_local(leg.previous_final_ik_pos_for_stability);
                let mut v10 = v7 - v9;
                v10.y *= 0.25;
                v = v + super::div(v10 * leg.blend_weight * k, num);
            }
        }
        if v.y > 0.0 {
            v.y = 0.0;
        }
        if f.stabilizing_speed < 1.0 {
            let duration = (0.001 + (1.0 - w(f.stabilizing_speed)) * 0.4) as f32;
            let (mut cur, mut sd) = (self.hips(h).stability_local_adjustement, self.hips(h).sd_stabil_adjustm);
            self.value_towards(env, &mut cur, v, &mut sd, duration);
            let hips = self.hips_mut(h);
            hips.stability_local_adjustement = cur;
            hips.sd_stabil_adjustm = sd;
        } else {
            self.hips_mut(h).stability_local_adjustement = v;
        }
        self.hips(h).stability_local_adjustement
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.CalculateStretchPreventerOffset()
    pub fn hips_stretch_preventer_offset(&mut self, env: &dyn LegsEnv, h: HipsId) -> Vec3 {
        let f = self.cfg.f;
        if f.hips_stretch_preventer < 0.0001 {
            return Vec3::ZERO;
        }
        let hips = self.hips(h);
        let mut zero = Vec3::ZERO;
        let mut num = 0.0f32;
        let mut last = hips.last_root_local_pos;
        last.y = 0.0;
        let last = self.sk.transform_point(self.base(), last);
        let limit = f64::from(f.limit_leg_stretch) * 0.975;
        for &i in &hips.child_legs {
            let leg = &self.legs[i];
            let stretch = leg.ik.stretch_value(&self.sk, leg.previous_final_ik_pos_for_stability);
            if f64::from(stretch) > limit {
                num += 1.0;
                let num2 = (f64::from(stretch) - f64::from(f.limit_leg_stretch) * 0.975) as f32;
                let mut vec = self.to_root_local_vec(last - leg.previous_final_ik_pos_for_stability);
                if vec.y > 0.0 {
                    vec.y = 0.0;
                }
                vec.x *= -0.6;
                vec.z *= -0.6;
                zero = zero + vec * mathf::clamp(num2 * 3.0, 0.0, 0.5);
            }
        }
        let off = if f.stretch_preventer_speed < 1.0 {
            let num3 = (f64::from(mathf::lerp_exact(8.0, 40.0, f.stretch_preventer_speed)) * f64::from(self.delta_time)) as f32;
            let cur = hips.stretch_preventer_off;
            if num > 0.0 { env.u_lerp_v(cur, super::div(zero, num), num3) } else { env.u_lerp_v(cur, Vec3::ZERO, num3 * 0.7) }
        } else {
            zero
        };
        self.hips_mut(h).stretch_preventer_off = off;
        off
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.CalculateGlueMovePush()
    pub fn hips_glue_move_push(&self, env: &dyn LegsEnv, h: HipsId) -> Vec3 {
        let mut zero = Vec3::ZERO;
        if self.glue_blend() < 0.0001 {
            return zero;
        }
        let f = self.cfg.f;
        let s = self.final_scale_reference;
        for &i in &self.hips(h).child_legs {
            let leg = &self.legs[i];
            let t = leg.glue.anim.transition_progress;
            if !((leg.g_attached || leg.glue.anim.during_leg_adjust_movement)
                && leg.glue.anim.leg_move_distance_factor > 0.055
                && t > 0.0
                && t < 1.0
                && leg.glue.anim.last_animation_glue_mode() == super::config::GlueMode::Idle)
            {
                continue;
            }
            let v = self.sk.transform_vector(leg.ankle_h.bone, leg.cfg.ankle_to_feet_end);
            let mut v2 = self.to_root_local(leg.previous_final_ik_pos_for_stability + v);
            v2.z = 0.0 - v2.z;
            let num = env.u_curve(&self.cfg.step.push_hips_on_move_curve, t);
            let mut v3_ = -v2 * num * 1.0;
            v3_.y = (f64::from(v3_.y) - f64::from(num) * f64::from(leg.glue.anim.leg_move_distance_factor) * f64::from(s) * 0.75) as f32;
            let mut v4 = if self.cfg.flags.normalize_push {
                let mut n2 = mathf::min(1.0, (f64::from(u::magnitude(v3_)) / (f64::from(s) * 0.33)) as f32);
                n2 *= n2;
                u::normalized_v(v3_) * s * 0.33 * n2
            } else {
                v3_
            };
            v4.y *= f.push_y_blend;
            zero = zero + v4 * leg.blend_weight;
        }
        zero
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.AnimateStepAdjustTo(Single)
    fn hips_animate_step_adjust_to(&mut self, env: &dyn LegsEnv, h: HipsId, mut y_offset: f32) {
        let f = self.cfg.f;
        if f.hips_height_step_speed >= 1.0 {
            self.hips_mut(h).step_height_adjust_offset = y_offset;
            return;
        }
        let landing_boost = self.landing_boost(env);
        let hips = self.hips(h);
        // Vanilla indexes `Owner.Legs` with the `ChildLegs` index.
        if self.cfg.hips_adjust_follow_leg_height && y_offset < hips.step_height_adjust_offset && hips.h_lowest_hit_leg != -1 {
            let mut p = self.to_root_local(self.legs[hips.h_lowest_hit_leg as usize].previous_final_ik_pos);
            p.y = (f64::from(p.y) - f64::from(self.final_scale_reference) * 0.325) as f32;
            if p.y > y_offset {
                y_offset = p.y;
            }
        }
        let smooth = env.u_lerp_unclamped(0.4, 0.01, landing_boost);
        let dt = self.delta_time;
        let hips = self.hips_mut(h);
        let mut sd = hips.sd_step_height_adjust_offset;
        hips.step_height_adjust_offset = env.u_smooth_damp(hips.step_height_adjust_offset, y_offset, &mut sd, smooth, 1_000_000.0, dt);
        hips.sd_step_height_adjust_offset = sd;
        hips.h_lowest_hit_leg = -1;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.CalculateBodyAdjust()
    pub fn hips_body_adjust(&mut self, env: &dyn LegsEnv, h: HipsId) -> f32 {
        self.hips_mut(h).last_hips_offset = 0.0;
        let f = self.cfg.f;
        if f.hips_height_step_blend <= 0.0 {
            return 0.0;
        }
        if self.grounded {
            let s = self.final_scale_reference;
            let mut lowest = v3(f32::MAX, f32::MAX, f32::MAX);
            let mut highest = v3(f32::MAX, f32::MAX, f32::MAX);
            let legs = self.hips(h).child_legs.clone();
            for (i, &l) in legs.iter().enumerate() {
                let leg = &self.legs[l];
                if !leg.raycast_hitted {
                    continue;
                }
                let p = self.to_root_local(leg.leg_ground_hit.point);
                if p.y <= 0.0 {
                    if f64::from(0.0 - p.y) < f64::from(f.body_step_down) * f64::from(s) && p.y < lowest.y {
                        lowest = p;
                        self.hips_mut(h).h_lowest_hit_leg = i as i32;
                    }
                } else if f64::from(p.y) < f64::from(f.max_body_step_up) * f64::from(s) && p.y < lowest.y {
                    highest = p;
                }
            }
            let mut flag = false;
            if lowest.x != f32::MAX && f.body_step_down > 0.0 && lowest.y <= 0.0 {
                self.hips_animate_step_adjust_to(env, h, lowest.y);
                flag = true;
            }
            if !flag && f.max_body_step_up > 0.0 && highest.x != f32::MAX {
                self.hips_animate_step_adjust_to(env, h, highest.y);
                flag = true;
            }
            if !flag {
                self.hips_animate_step_adjust_to(env, h, 0.0);
            }
        } else {
            self.hips_animate_step_adjust_to(env, h, 0.0);
        }
        let w = f64::from;
        let num = (w(self.hips_blend_weight()) * w(self.main_blend) * w(self.is_grounded_blend) * w(self.ragdolled_disabler_blend)) as f32;
        let ly = self.sk.lossy_scale(self.base()).y;
        let hips = self.hips_mut(h);
        hips.last_hips_offset = (w(hips.step_height_adjust_offset) * w(ly) * w(num)) as f32;
        hips.last_hips_offset
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.CalculateStretchReadjust()
    pub fn hips_stretch_readjust(&mut self, env: &dyn LegsEnv, h: HipsId) -> Vec3 {
        let mut zero = Vec3::ZERO;
        let limit = self.cfg.f.limit_leg_stretch;
        for &i in &self.hips(h).child_legs {
            let leg = &self.legs[i];
            let v = leg.final_ik_pos - zero;
            if leg.ik.stretch_value(&self.sk, v) > limit {
                zero = zero + (v - leg.ik.not_stretched_position_towards(&self.sk, v, limit));
            }
        }
        zero = self.to_root_local_vec(zero);
        let dt = self.delta_time;
        let hips = self.hips_mut(h);
        let mut sd = hips.sd_readj;
        hips.re_adjust_local = env.u_smooth_damp_v(hips.re_adjust_local, zero, &mut sd, 0.1, 10_000_000.0, dt);
        hips.sd_readj = sd;
        hips.re_adjust_local
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.HipsReference.SmoothPushOffset(Vector3,Single)
    pub fn hips_smooth_push_offset(&mut self, env: &dyn LegsEnv, h: HipsId, push: Vec3, duration: f32) -> Vec3 {
        let (mut cur, mut sd) = (self.hips(h).push_smoothed, self.hips(h).sd_push_smoothed);
        self.value_towards(env, &mut cur, push, &mut sd, duration);
        let hips = self.hips_mut(h);
        hips.push_smoothed = cur;
        hips.sd_push_smoothed = sd;
        cur
    }
}
