//! `BaseHelicopter.MovementUpdate` and `PlayerHelicopter`'s ground branches: what a fixed step puts on the Rigidbody and
//! the wheels. The caller holds both.
//! TODO(exact): `damageTorque` (AddDamageTorque's callers are not ported).

use rsf_unity::{arr, mathf};

use crate::heli::Heli;
use crate::math::{V3, add, scale};

/// `HotAirBalloon.serviceCeiling` and `minimumAltitudeTerrain` (`GetServiceCeiling`, `GetMinimumAltitudeTerrain`).
const SERVICE_CEILING: f32 = 175.0;
const MINIMUM_ALTITUDE_TERRAIN: f32 = 25.0;
const HOVER_FORCE_SCALE: f32 = 0.99;
const UP: V3 = [0.0, 1.0, 0.0];

/// The prefab's flight and wheel constants.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HeliTune {
    pub engine_thrust_max: f32,
    pub torque_scale: V3,
    pub alt_force_dot_min: f32,
    pub lift_fraction: f32,
    pub thrust_lerp_speed: f32,
    pub motor_force: f32,
    pub brake_force: f32,
}

/// The fields `MovementUpdate` and `ApplyHandbrake` keep.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flight {
    pub current_throttle: f32,
    pub avg_thrust: f32,
    pub avg_terrain_height: f32,
    recent_velocities: [f32; 10],
    recent_index: usize,
}

/// The helicopter's transform and Rigidbody at a fixed step.
#[derive(Debug, Clone, Copy)]
pub struct HeliBody {
    pub up: V3,
    pub y: f32,
    /// `TerrainMeta.HeightMap.GetHeight(position)`
    pub ground: f32,
    pub mass: f32,
    /// `Physics.gravity.y`
    pub gravity: f32,
    pub dt: f32,
}

/// `AddRelativeTorque`, then the three `AddForce`s in order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Forces {
    pub relative_torque: Option<V3>,
    pub forces: [V3; 3],
}

/// port: BaseHelicopter.MovementUpdate
pub fn movement(h: &mut Heli, t: &HeliTune, b: &HeliBody) -> Forces {
    rsf_vectors::cover::hit("BaseHelicopter.MovementUpdate");
    let (mut throttle, mut pitch, mut yaw, mut roll) = (h.throttle, h.pitch, h.yaw, h.roll);
    if h.auto_hover {
        throttle = mathf::clamp((50.0 - b.y) * 0.01, -1.0, 1.0);
        (pitch, yaw, roll) = (0.0, 0.0, 0.0);
    }
    let f = &mut h.flight;
    let mut relative_torque = None;
    if h.ground_control {
        f.current_throttle = -0.75;
    } else {
        f.current_throttle = mathf::clamp(mathf::lerp(f.current_throttle, throttle, 2.0 * b.dt), -0.8, 1.0);
        if pitch != 0.0 || roll != 0.0 || yaw != 0.0 {
            relative_torque = Some([pitch * t.torque_scale[0], yaw * t.torque_scale[1], roll * t.torque_scale[2]]);
        }
    }
    f.avg_thrust = mathf::lerp(f.avg_thrust, t.engine_thrust_max * f.current_throttle, b.dt * t.thrust_lerp_speed);
    let upright = mathf::clamp01(arr::dot(b.up, UP));
    let mut lift = mathf::inverse_lerp(h.lift_dot_max, 1.0, upright);
    let floor = if b.ground > MINIMUM_ALTITUDE_TERRAIN { b.ground } else { MINIMUM_ALTITUDE_TERRAIN };
    f.avg_terrain_height = mathf::lerp(f.avg_terrain_height, floor, b.dt);
    let ceiling = f.avg_terrain_height + SERVICE_CEILING;
    lift *= 1.0 - mathf::inverse_lerp(ceiling - 20.0, ceiling, b.y);
    let tilt = 1.0 - mathf::inverse_lerp(t.alt_force_dot_min, 1.0, upright);
    let climb = scale(scale(scale(scale(UP, t.engine_thrust_max), t.lift_fraction), f.current_throttle), lift);
    let lean = arr::normalized(arr::sub(b.up, UP));
    let side = scale(scale(scale(lean, t.engine_thrust_max), f.current_throttle), tilt);
    let weight = b.mass * -b.gravity;
    let hover = scale(scale(scale(b.up, weight), lift), HOVER_FORCE_SCALE);
    Forces { relative_torque, forces: [hover, climb, side] }
}

/// port: PlayerHelicopter.ApplyForceAtWheels — (gasScale, brakeScale, turning of a steering wheel).
/// TODO(exact): `isPushing`.
pub fn wheel_scales(h: &Heli, on: bool) -> (f32, f32, f32) {
    if !h.ground_control {
        return (0.0, 20.0, 0.0);
    }
    (if on { h.throttle } else { 0.0 }, if h.throttle == 0.0 { 50.0 } else { 0.0 }, h.yaw)
}

/// port: PlayerHelicopter.ApplyForceWithoutWheels — the forward force and yaw torque in the body's space, then the
/// hover force in the world's.
pub fn without_wheels(h: &Heli, t: &HeliTune, up: V3, mass: f32, gravity: f32) -> Option<(V3, V3, V3)> {
    let forward = scale(scale(scale([0.0, 0.0, 1.0], h.throttle), t.motor_force), 15.0);
    h.ground_control.then(|| (forward, [0.0, h.yaw * t.torque_scale[1], 0.0], scale(scale(up, mass * -gravity), HOVER_FORCE_SCALE)))
}

/// port: PlayerHelicopter.ApplyHandbrake — its velocity window; whether the body goes to sleep.
pub fn handbrake_sleeps(h: &mut Heli, velocity: V3, now: f32) -> bool {
    let f = &mut h.flight;
    f.recent_velocities[f.recent_index] = arr::sqr_magnitude(velocity);
    f.recent_index = (f.recent_index + 1) % f.recent_velocities.len();
    f.recent_velocities.iter().all(|&v| v < 0.05) && now > h.last_engine_on_time + 5.0
}

/// The forces' sum, for callers that need one vector.
pub fn total(f: &Forces) -> V3 {
    add(add(f.forces[0], f.forces[1]), f.forces[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINI: HeliTune = HeliTune {
        engine_thrust_max: 3000.0,
        torque_scale: [400.0, 400.0, 200.0],
        alt_force_dot_min: 0.85,
        lift_fraction: 0.25,
        thrust_lerp_speed: 4.0,
        motor_force: 50.0,
        brake_force: 250.0,
    };

    fn body(up: V3, y: f32) -> HeliBody {
        HeliBody { up, y, ground: 0.0, mass: 250.0, gravity: -9.81, dt: 0.0625 }
    }

    #[test]
    fn full_throttle_outlifts_gravity_below_the_ceiling_only() {
        let mut h = Heli { throttle: 1.0, lift_dot_max: 0.5, ..Default::default() };
        for _ in 0..80 {
            movement(&mut h, &MINI, &body(UP, 50.0));
        }
        assert!(total(&movement(&mut h, &MINI, &body(UP, 50.0)))[1] > 250.0 * 9.81);
        assert_eq!(total(&movement(&mut h, &MINI, &body(UP, 400.0)))[1], 0.0);
    }

    #[test]
    fn the_handbrake_sleeps_after_ten_slow_steps_and_five_seconds() {
        let mut h = Heli::default();
        for _ in 0..9 {
            handbrake_sleeps(&mut h, [1.0, 0.0, 0.0], 9.0);
        }
        let slept: Vec<bool> = (0..10).map(|_| handbrake_sleeps(&mut h, [0.0; 3], 9.0)).collect();
        assert_eq!(slept.iter().position(|&s| s), Some(9));
        assert!(!handbrake_sleeps(&mut h, [0.0; 3], 4.0));
    }
}
