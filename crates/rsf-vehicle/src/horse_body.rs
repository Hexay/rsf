//! `RidableHorse`'s body answers (speed, reversing, sliding, hand brake, alignment) and dung, and
//! `DiverPropulsionVehicle`'s small server pieces.

use crate::entity::BodyEnv;
use crate::math::{V3, scale};

/// `Modifier.ModifierType` values read here.
pub const HORSE_GALLOP_SPEED: i32 = 20;
pub const HORSE_DUNG_PRODUCTION_BOOST: i32 = 21;
const RESERVED6: i32 = 0x4000;

pub trait HorseBodyEnv: BodyEnv {
    /// `modifiers.GetValue(type, default)` (`None`: no `HorseModifiers`).
    fn modifier_value(&mut self, ent: u64, ty: i32, default: f32) -> Option<f32>;
    /// `wheelCollider.brakeTorque` / `.motorTorque`
    fn set_wheel_torque(&mut self, ent: u64, brake: f32, motor: f32);
    /// `wheelCollider.forwardFriction.stiffness` / `.sidewaysFriction.stiffness`
    fn set_wheel_friction_stiffness(&mut self, ent: u64, forward: f32, sideways: f32);
    /// `RidableHorse.DoDung()`
    fn do_dung(&mut self, ent: u64);
    /// `WaterLevel.GetWaterInfo(pos, waves: true, volumes: true, ent)` if valid: `(overallDepth, surfaceLevel)`.
    fn water_info(&mut self, ent: u64, pos: V3) -> Option<(f32, f32)>;
    /// `AnyMounted()`
    fn any_mounted_of(&mut self, ent: u64) -> bool;
}

/// port: RidableHorse.GetCurrentSpeed() — server side.
pub fn horse_current_speed(env: &mut dyn HorseBodyEnv, ent: u64) -> f32 {
    env.body_velocity(ent).map_or(0.0, crate::math::magnitude)
}

/// port: RidableHorse.IsReversing()
pub fn horse_is_reversing(env: &mut dyn HorseBodyEnv, ent: u64) -> bool {
    let v = env.body_velocity(ent).unwrap_or_default();
    let f = env.forward(ent);
    crate::math::dot(v, f) < -0.1
}

/// The `RidableHorse` fields [`horse_should_slide`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Slope {
    pub is_sliding: bool,
    pub ground_angle: f32,
    pub normal_variation: f32,
    pub ground_angle_slide_threshold: f32,
    pub normal_variation_slide_threshold: f32,
    pub ground_angle_slide_threshold_forced: f32,
}

/// port: RidableHorse.ShouldSlide()
pub fn horse_should_slide(env: &mut dyn HorseBodyEnv, ent: u64, s: &Slope) -> bool {
    let starts = !s.is_sliding && s.ground_angle > s.ground_angle_slide_threshold && s.normal_variation < s.normal_variation_slide_threshold;
    if starts || s.ground_angle > s.ground_angle_slide_threshold_forced {
        return true;
    }
    let v = env.body_velocity(ent).unwrap_or_default();
    let f = env.forward(ent);
    crate::math::dot(v, [-f[0], -f[1], -f[2]]) > 4.0
}

/// port: RidableHorse.ApplyHandBrake()
pub fn horse_apply_hand_brake(env: &mut dyn HorseBodyEnv, ent: u64, averaged_up: V3) {
    let v = crate::math::project_on_plane([0.0, -1.0, 0.0], averaged_up);
    let mass = env.body_mass(ent);
    env.add_force(ent, scale(scale([-v[0], -v[1], -v[2]], mass), 10.0));
    env.set_wheel_torque(ent, 10000.0, 0.0);
}

/// port: RidableHorse.AlignWithNormal(Vector3,Boolean)
pub fn horse_align_with_normal(env: &mut dyn HorseBodyEnv, ent: u64, normal: V3, force: bool) {
    let n = crate::math::normalized(normal);
    let fwd = env.forward(ent);
    let mut v = crate::math::normalized(crate::math::project_on_plane(fwd, n));
    if crate::math::eq(v, [0.0; 3]) {
        v = fwd;
    }
    let q = env.look_rotation(v, [0.0, 1.0, 0.0]);
    let rot = if force {
        q
    } else {
        let r = env.body_rotation(ent);
        let t = (5.0 * env.fixed_dt() as f64) as f32;
        env.slerp(r, q, t)
    };
    env.move_rotation(ent, rot);
}

/// port: RidableHorse.SetWheelStiffness(Single,Single)
pub fn horse_set_wheel_stiffness(env: &mut dyn HorseBodyEnv, ent: u64, forward: f32, sideways: f32) {
    env.set_wheel_friction_stiffness(ent, forward, sideways);
}

/// port: RidableHorse.DamageFromFalling(Single,Boolean)
pub fn horse_damage_from_falling(impact_speed: f32, check_airtime: bool, air_time: f32) -> f32 {
    if impact_speed > 5.0 && (!check_airtime || air_time > 0.4) { ((impact_speed as f64 - 5.0) * 10.0) as f32 } else { 0.0 }
}

/// port: RidableHorse.GetTopSpeed() — `last_gait_max_speed` = `gaits[^1].maxSpeed`.
pub fn horse_top_speed(env: &mut dyn HorseBodyEnv, ent: u64, last_gait_max_speed: f32, equipment_speed_mod: f32, breed_max_speed: f32) -> f32 {
    let num = ((last_gait_max_speed as f64 + equipment_speed_mod as f64) * breed_max_speed as f64) as f32;
    let num2 = env.modifier_value(ent, HORSE_GALLOP_SPEED, 0.0).unwrap_or(0.0);
    num + num2
}

/// port: RidableHorse.IsDrowning()
pub fn horse_is_drowning(is_swimming: bool, stamina_fraction: f32) -> bool {
    is_swimming && stamina_fraction < 0.02
}

/// `RidableHorse`'s dung state and its prefab rates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Dung {
    pub pending_calories: f32,
    pub production: f32,
    pub has_item: bool,
    pub time_scale: f32,
    pub calories_to_digest_per_hour: f32,
    pub produced_per_calorie: f32,
}

/// port: RidableHorse.UpdateDung(Single)
pub fn horse_update_dung(env: &mut dyn HorseBodyEnv, ent: u64, d: &mut Dung, mut delta_time: f32) {
    if d.pending_calories < 0.01 || !d.has_item {
        return;
    }
    delta_time *= d.time_scale;
    let num = env.modifier_value(ent, HORSE_DUNG_PRODUCTION_BOOST, 1.0).unwrap_or(1.0);
    delta_time *= num;
    if delta_time < 0.01 {
        return;
    }
    let b = (d.calories_to_digest_per_hour as f64 / 3600.0 * delta_time as f64) as f32;
    let num2 = if d.pending_calories < b { d.pending_calories } else { b };
    let num3 = num2 * d.produced_per_calorie;
    d.production += num3;
    d.pending_calories -= num2;
    if d.production >= 1.0 {
        env.do_dung(ent);
    }
}

/// port: DiverPropulsionVehicle.GetLocalVelocityServer()
pub fn dpv_local_velocity_server(env: &mut dyn HorseBodyEnv, ent: u64) -> V3 {
    env.body_velocity(ent).unwrap_or_default()
}

/// port: DiverPropulsionVehicle.GetWaterInfo(BaseEntity,Transform,Single&,Single&) — `(surfaceY, depth)`.
pub fn dpv_water_info(env: &mut dyn HorseBodyEnv, ent: u64, reference: V3) -> (f32, f32) {
    match env.water_info(ent, reference) {
        Some((depth, surface)) => (surface, depth),
        None => ((reference[1] as f64 - 1.0) as f32, 0.0),
    }
}

/// `DiverPropulsionVehicle`'s water readings.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DpvWater {
    pub level_y: f32,
    pub depth_here: f32,
    pub our_depth_in_water_y: f32,
}

/// port: DiverPropulsionVehicle.UpdateWaterInfo()
pub fn dpv_update_water_info(env: &mut dyn HorseBodyEnv, ent: u64, w: &mut DpvWater) {
    let p = env.position(ent);
    (w.level_y, w.depth_here) = dpv_water_info(env, ent, p);
    w.our_depth_in_water_y = w.level_y - env.position(ent)[1];
}

/// port: RidableHorse.GetSpeedFraction() — `top_speed` is `GetTopSpeed()`.
pub fn horse_speed_fraction(env: &mut dyn HorseBodyEnv, ent: u64, top_speed: f32) -> f32 {
    crate::math::clamp01((horse_current_speed(env, ent) as f64 / top_speed as f64) as f32)
}

/// port: RidableHorse.IsStopped()
pub fn horse_is_stopped(env: &mut dyn HorseBodyEnv, ent: u64, is_sliding: bool, top_speed: f32) -> bool {
    !is_sliding && horse_speed_fraction(env, ent, top_speed) < 0.05
}

/// port: RidableHorse.GetTurnSpeed() — `turn_speed` is `GetCurrentGait().turnSpeed`.
pub fn horse_turn_speed(env: &mut dyn HorseBodyEnv, ent: u64, turn_speed: f32, is_swimming: bool) -> f32 {
    if is_swimming {
        return turn_speed * 0.8;
    }
    if horse_is_reversing(env, ent) {
        return turn_speed * 0.7;
    }
    turn_speed
}

/// port: DiverPropulsionVehicle.UpdateMovementState()
pub fn dpv_update_movement_state(env: &mut dyn HorseBodyEnv, ent: u64) {
    let on = env.body_is_sleeping(ent) && !env.any_mounted_of(ent);
    env.set_flag_scoped(ent, RESERVED6, on);
}

/// port: DiverPropulsionVehicle.get_IsActive()
pub fn dpv_is_active(flags: i32) -> bool {
    flags & RESERVED6 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falling_damage_needs_speed_and_airtime() {
        assert_eq!(horse_damage_from_falling(7.0, true, 0.5), 20.0);
        assert_eq!(horse_damage_from_falling(7.0, true, 0.3), 0.0);
        assert_eq!(horse_damage_from_falling(4.0, false, 1.0), 0.0);
        assert!(dpv_is_active(0));
    }
}
