//! `Snowmobile`'s drive force and its levelling torque in the air. Input, engine and fuel: `ride`; terrain drag: `terrain`.

use rsf_unity::arr::{angle, arr4, cross, vec3};
use rsf_unity::unity::angle_axis;

use crate::math::{V3, magnitude, project_on_plane, rotate, scale};
use crate::ram::performance_fraction;

/// `engineKW`, `airControlStability`, `airControlPower`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SnowTune {
    pub engine_kw: i32,
    pub air_control_stability: f32,
    pub air_control_power: f32,
}

/// port: Snowmobile.GetMaxDriveForce
pub fn max_drive_force(tune: &SnowTune, health_fraction: f32) -> f32 {
    (f64::from(tune.engine_kw as f32) * 10.0 * f64::from(performance_fraction(health_fraction))) as f32
}

/// port: Snowmobile.GetMaxForwardSpeed — `mass` is the body's.
pub fn max_forward_speed(tune: &SnowTune, health_fraction: f32, mass: f32) -> f32 {
    (f64::from(max_drive_force(tune, health_fraction)) / f64::from(mass) * 15.0) as f32
}

/// The body as `VehicleFixedUpdate` reads it off the ground.
#[derive(Debug, Clone, Copy)]
pub struct Airborne {
    pub ground_normal: V3,
    pub right: V3,
    pub up: V3,
    pub angular_velocity: V3,
}

/// `VehicleFixedUpdate`'s torque towards the ground's slope; `None` over ground steeper than 45 degrees.
pub fn air_torque(tune: &SnowTune, b: &Airborne) -> Option<V3> {
    let w = f64::from;
    let normal = project_on_plane(b.ground_normal, [b.right[0], 0.0, b.right[2]]);
    if angle(normal, [0.0, 1.0, 0.0]) > 45.0 {
        return None;
    }
    let turn = (w(magnitude(b.angular_velocity)) * w(57.29578f32) * w(tune.air_control_stability) / w(tune.air_control_power)) as f32;
    let up = rotate(arr4(angle_axis(turn, vec3(b.angular_velocity))), b.up);
    Some(scale(scale(cross(up, normal), tune.air_control_power), tune.air_control_power))
}
