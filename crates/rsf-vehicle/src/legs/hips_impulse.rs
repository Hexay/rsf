//! `LegsAnimator` hip impulses (`ImpulseExecutor`, `Hips_Calc_*Impulses*`). Nothing on the horse
//! adds one (`User_AddImpulse` is a module/user call), so `Impulses` stays empty.

use rsf_unity::unity::{self as u, native};

use super::animator::LegsAnimator;
use super::{LegsEnv, Vec3};

/// `LegsAnimator.ImpulseExecutor` (curves as keys).
#[derive(Debug, Clone, PartialEq)]
pub struct Impulse {
    pub elapsed: f32,
    pub power_multiplier: f32,
    pub impulse_duration: f32,
    pub world_translation: Vec3,
    pub local_translation: Vec3,
    pub inherit_elasticness: f32,
    pub hips_rotation: Vec3,
    pub align_desired: bool,
    pub impulse_curve: Vec<[f32; 4]>,
    pub y_axis_multiply_curve: Vec<[f32; 4]>,
}

impl Impulse {
    fn progress(&self) -> f32 {
        if self.impulse_duration != 0.0 { self.elapsed / self.impulse_duration } else { 1.0 }
    }
}

/// `_Impulses*` accumulators of `Hips_Calc_UpdateImpulses`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ImpulseSums {
    pub do_world: bool,
    pub do_local: bool,
    pub do_hips: bool,
    pub world_push: Vec3,
    pub world_push_inherit: Vec3,
    pub local_push: Vec3,
    pub local_push_inherit: Vec3,
    pub hips_rotation: Vec3,
    pub rotation_elastic: Vec3,
}

impl LegsAnimator {
    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_Calc_UpdateImpulses()
    pub fn hips_calc_update_impulses(&mut self, env: &dyn LegsEnv) {
        self.imp.do_local = false;
        self.imp.do_world = false;
        self.imp.do_hips = false;
        if self.impulses.is_empty() {
            return;
        }
        if f64::from(self.cfg.f.impulses_duration_multiplier) < 0.001 {
            self.cfg.f.impulses_duration_multiplier = 1.0;
        }
        let f = self.cfg.f;
        let mut s = self.imp;
        s.world_push = Vec3::ZERO;
        s.world_push_inherit = Vec3::ZERO;
        s.local_push = Vec3::ZERO;
        s.local_push_inherit = Vec3::ZERO;
        s.hips_rotation = Vec3::ZERO;
        let normalized = u::normalized_v(self.desired_movement_direction);
        let base_rot = self.sk.rotation(self.base());
        let base_fwd = u::normalized_v(self.sk.forward(self.base()));
        let split = |push: &mut Vec3, inherit: &mut Vec3, elastic: f32, v: Vec3| {
            if elastic <= 0.0 {
                *push = *push + v;
            } else if elastic >= 1.0 {
                *inherit = *inherit + v;
            } else {
                *push = *push + v * (1.0 - elastic);
                *inherit = *inherit + v * elastic;
            }
        };
        let mut impulses = std::mem::take(&mut self.impulses);
        for value in &mut impulses {
            value.elapsed += self.delta_time / f.impulses_duration_multiplier;
            let p = value.progress();
            let evaluation = env.u_curve(&value.impulse_curve, p);
            let elastic = value.inherit_elasticness;
            if !u::eq_v(value.world_translation, Vec3::ZERO) {
                let v = value.world_translation * evaluation * value.power_multiplier * f.impulses_power_multiplier;
                split(&mut s.world_push, &mut s.world_push_inherit, elastic, v);
            }
            if !u::eq_v(value.local_translation, Vec3::ZERO) {
                let off = value.local_translation * evaluation * value.power_multiplier;
                let mut v2 = off * (f64::from(f.impulses_power_multiplier) * f64::from(self.final_scale_reference)) as f32;
                v2.y *= env.u_curve(&value.y_axis_multiply_curve, p);
                let mut flag = true;
                if value.align_desired && !u::eq_v(self.desired_movement_direction, Vec3::ZERO) {
                    flag = false;
                    v2 = u::rotate(u::mul(base_rot, native::from_to_rotation_q(base_fwd, normalized)), v2);
                    split(&mut s.world_push, &mut s.world_push_inherit, elastic, v2);
                }
                if flag {
                    split(&mut s.local_push, &mut s.local_push_inherit, elastic, v2);
                }
            }
            if !u::eq_v(value.hips_rotation, Vec3::ZERO) {
                let mut r = value.hips_rotation;
                if value.align_desired && u::dot_v(base_fwd, normalized) < 0.0 {
                    r.z = 0.0 - r.z;
                }
                let k = (f64::from(f.impulses_power_multiplier) * f64::from(evaluation) * f64::from(value.power_multiplier)) as f32;
                s.hips_rotation = s.hips_rotation + r * k;
            }
        }
        impulses.retain(|i| !(i.elapsed >= i.impulse_duration));
        self.impulses = impulses;
        let nz = |v: Vec3| !u::eq_v(v, Vec3::ZERO);
        if nz(s.world_push) || nz(s.world_push_inherit) {
            s.do_world = true;
        }
        if nz(s.local_push) || nz(s.local_push_inherit) {
            s.do_local = true;
        }
        if nz(s.hips_rotation) {
            s.do_hips = true;
        }
        self.imp = s;
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_Calc_ApplyImpulsesInherit()
    pub fn hips_calc_apply_impulses_inherit(&mut self) {
        let s = self.imp;
        if s.do_local {
            self.hips_stability_local_offset = self.hips_stability_local_offset + s.local_push_inherit * self.main_blend;
        }
        if s.do_world {
            self.hips_stability_local_offset = self.hips_stability_local_offset + self.to_root_local_vec(s.world_push_inherit * self.main_blend);
        }
        if s.do_hips || !u::eq_v(s.rotation_elastic, Vec3::ZERO) {
            self.hips_rotation_muscle.update(self.delta_time, s.hips_rotation);
            self.imp.rotation_elastic = self.hips_rotation_muscle.procedural_euler_angles;
            self.hips_modules_extra_rot_offset = self.hips_modules_extra_rot_offset + self.imp.rotation_elastic;
        }
    }

    /// port: FIMSpace.FProceduralAnimation.LegsAnimator.Hips_Calc_ApplyImpulses()
    pub fn hips_calc_apply_impulses(&mut self) {
        if self.imp.do_local {
            self.last_applied_hips_final_position = self.last_applied_hips_final_position + self.root_to_world_vec(self.imp.local_push * self.main_blend);
        }
        if self.imp.do_world {
            self.last_applied_hips_final_position = self.last_applied_hips_final_position + self.imp.world_push * self.main_blend;
        }
    }
}
