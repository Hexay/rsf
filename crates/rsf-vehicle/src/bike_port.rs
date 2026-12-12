//! `Bike` input flags and drive force (Bike.cs; the PD stabilisers: bike_stab_port). Breadth pass:
//! unwired. Float expressions evaluate in double and round at the store (Mono).

use crate::math::{inverse_lerp, lerp};

const RESERVED6: i32 = 0x4000;
const RESERVED8: i32 = 0x1_0000;
const RESERVED9: i32 = 0x2_0000;
const RESERVED10: i32 = 0x4_0000;

/// `Bike`'s inspector tuning (prefab defaults).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BikeTune {
    pub engine_kw: i32,
    pub pitch_stab_p: f32,
    pub pitch_stab_d: f32,
    pub two_wheel_roll_stab_p: f32,
    pub two_wheel_roll_stab_d: f32,
    pub many_wheel_stab_p: f32,
    pub many_wheel_stab_d: f32,
    pub air_control_torque_power: f32,
    pub sprint_boost_percent: f32,
    pub max_lean_speed: f32,
    pub left_max_lean: f32,
    pub right_max_lean: f32,
    pub snowmobile_driving_style: bool,
    pub has_sidecar: bool,
    /// `carSettings.maxSteerAngle`
    pub max_steer_angle: f32,
}

impl Default for BikeTune {
    fn default() -> Self {
        Self {
            engine_kw: 59,
            pitch_stab_p: 0.01,
            pitch_stab_d: 0.005,
            two_wheel_roll_stab_p: 100.0,
            two_wheel_roll_stab_d: 10.0,
            many_wheel_stab_p: 40.0,
            many_wheel_stab_d: 10.0,
            air_control_torque_power: 0.04,
            sprint_boost_percent: 0.3,
            max_lean_speed: 20.0,
            left_max_lean: 60.0,
            right_max_lean: 60.0,
            snowmobile_driving_style: false,
            has_sidecar: false,
            max_steer_angle: 0.0,
        }
    }
}

/// `Bike`'s PD stabiliser memory.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BikeStab {
    pub prev_pitch_stab_error: f32,
    pub prev_roll_stab_error: f32,
    pub prev_roll_stab_roll: f32,
}

/// port: Bike.get_IsSprinting
pub fn is_sprinting(flags: i32) -> bool {
    flags & RESERVED9 != 0
}

/// port: Bike.get_IsBunnyhopping
pub fn is_bunnyhopping(flags: i32) -> bool {
    flags & RESERVED10 != 0
}

/// port: Bike.get_SprintInput
pub fn sprint_input(flags: i32) -> bool {
    flags & RESERVED6 != 0
}

/// port: Bike.get_DuckInput
pub fn duck_input(flags: i32) -> bool {
    flags & RESERVED8 != 0
}

/// port: Bike.get_SteerInput — `_steer` (the setter clamps to ±1).
pub fn steer_input(steer: f32) -> f32 {
    steer
}

/// port: Bike.GetSteerInput
pub fn get_steer_input(steer: f32) -> f32 {
    steer_input(steer)
}

/// port: Bike.GetPerformanceFraction
pub fn performance_fraction(health_fraction: f32) -> f32 {
    let t = inverse_lerp(0.25, 0.5, health_fraction);
    lerp(0.5, 1.0, t)
}

/// port: Bike.GetMaxDriveForce
pub fn max_drive_force(tune: &BikeTune, health_fraction: f32, flags: i32) -> f32 {
    let mut num = (tune.engine_kw as f32 as f64 * 10.0 * performance_fraction(health_fraction) as f64) as f32;
    if is_sprinting(flags) {
        num = (num as f64 * (1.0 + tune.sprint_boost_percent as f64)) as f32;
    }
    num
}

/// port: Bike.GetMaxForwardSpeed — `mass` is `Mass` (the body's).
pub fn max_forward_speed(tune: &BikeTune, health_fraction: f32, flags: i32, mass: f32) -> f32 {
    let mut num = (max_drive_force(tune, health_fraction, flags) as f64 / mass as f64 * 15.0) as f32;
    if is_sprinting(flags) {
        num = (num as f64 * (1.0 + tune.sprint_boost_percent as f64)) as f32;
    }
    num
}

/// port: Bike.GetAdjustedDriveForce
pub fn adjusted_drive_force(tune: &BikeTune, health_fraction: f32, flags: i32, abs_speed: f32, top_speed: f32) -> f32 {
    let bias = lerp(0.3, 0.75, performance_fraction(health_fraction));
    let x = (1.0 - abs_speed as f64 / top_speed as f64) as f32;
    (max_drive_force(tune, health_fraction, flags) as f64 * crate::module_engine::biased_lerp(x, bias) as f64) as f32
}

/// port: Bike.GetSteerMaxMult — `burnout` is `inBurnoutMode`.
pub fn steer_max_mult(speed: f32, burnout: bool) -> f32 {
    if speed < 0.0 {
        0.5
    } else if burnout {
        1.35
    } else {
        1.0
    }
}

/// port: Bike.GetModifiedDrag — `base` is GroundVehicle's.
pub fn modified_drag(base: f32, is_on: bool, has_driver: bool) -> f32 {
    if !is_on && !has_driver { base.max(0.5) } else { base }
}

/// `PreInitShared`'s presence flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BikeParts {
    pub has_extra_wheel: bool,
    pub has_sidecar: bool,
    pub has_damage_fx: bool,
}

/// port: Bike.PreInitShared — then `base.PreInitShared()` (`base_pre_init`).
pub fn pre_init_shared(extra_wheel_collider: bool, sidecar_hinge: bool, medium_damage_fx: bool, base_pre_init: &mut dyn FnMut()) -> BikeParts {
    let p = BikeParts { has_extra_wheel: extra_wheel_collider, has_sidecar: sidecar_hinge, has_damage_fx: medium_damage_fx };
    base_pre_init();
    p
}

/// `CarWheel` slots `GetWheels` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BikeWheel {
    Front,
    Rear,
    Extra,
}

/// port: Bike.GetWheels — built once and cached by vanilla; the order is fixed.
pub fn get_wheels(has_extra_wheel: bool) -> &'static [BikeWheel] {
    if has_extra_wheel { &[BikeWheel::Front, BikeWheel::Rear, BikeWheel::Extra] } else { &[BikeWheel::Front, BikeWheel::Rear] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bike_stab_port::*;
    use crate::math::V3;

    #[derive(Default)]
    struct E {
        euler: V3,
        grounded: bool,
        torques: Vec<(V3, bool)>,
    }

    impl BikeBodyEnv for E {
        fn local_euler_angles(&mut self, _: u64) -> V3 { self.euler }
        fn add_relative_torque(&mut self, _: u64, t: V3, vc: bool) { self.torques.push((t, vc)) }
        fn is_kinematic(&mut self, _: u64) -> bool { false }
        fn grounded(&mut self, _: u64) -> bool { self.grounded }
        fn pd_direction_stab(&mut self, _: u64) {}
        fn sync_sidecar_capsule(&mut self, _: u64) {}
        fn raycast_down_normal(&mut self, _: u64) -> Option<V3> { None }
        fn right(&mut self, _: u64) -> V3 { [1.0, 0.0, 0.0] }
        fn up(&mut self, _: u64) -> V3 { [0.0, 1.0, 0.0] }
        fn angular_velocity(&mut self, _: u64) -> V3 { [0.0; 3] }
        fn inverse_transform_direction(&mut self, _: u64, v: V3) -> V3 { v }
    }

    #[test]
    fn drive_force_and_sprint_boost() {
        let t = BikeTune::default();
        assert_eq!(performance_fraction(1.0), 1.0);
        assert_eq!(performance_fraction(0.1), 0.5);
        assert_eq!(max_drive_force(&t, 1.0, 0), 590.0);
        assert_eq!(max_drive_force(&t, 1.0, RESERVED9), (590.0f64 * 1.3f32 as f64) as f32);
        assert_eq!(max_forward_speed(&t, 1.0, 0, 59.0), 150.0);
    }

    #[test]
    fn pitch_stab_wraps_euler_and_remembers_error() {
        let mut e = E { euler: [350.0, 0.0, 0.0], ..Default::default() };
        let mut s = BikeStab::default();
        pd_pitch_stab(&mut e, 1, &BikeTune::default(), &mut s, 0.02);
        assert_eq!(s.prev_pitch_stab_error, 10.0);
        let x = e.torques[0].0[0];
        assert_eq!(x, (0.01f32 as f64 * 10.0 + 0.005f32 as f64 * 500.0) as f32);
    }

    #[test]
    fn airborne_sprint_pitches_forward() {
        let mut e = E::default();
        let mut s = BikeStab::default();
        let t = BikeTune { max_steer_angle: 30.0, ..Default::default() };
        awake_bike_physics_tick(&mut e, 1, &t, &mut s, RESERVED6, 5.0, 0.0, 0.02);
        assert_eq!(e.torques.last().map(|t| t.0[0]), Some(-0.04));
        assert_eq!(get_wheels(true).len(), 3);
    }
}
