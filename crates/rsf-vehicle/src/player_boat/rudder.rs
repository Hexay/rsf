//! `PlayerBoat.RudderTorque`: what the wheel's steering turns the boat with.

use rsf_unity::arr::{V3, dot, sqr_magnitude};

/// `RudderInDeadzone`'s bound on the steering.
const DEADZONE: f32 = 0.02;
/// The least share of its full strength while the boat moves, and the share when it hardly does.
const LEAST: f32 = 0.6;
const ADRIFT: f32 = 0.3;

/// port: PlayerBoat.RudderInDeadzone
pub fn rudder_in_deadzone(steering: f32) -> bool {
    steering.abs() < DEADZONE
}

/// port: PlayerBoat.RudderTorque — the acceleration torque about the boat's own up; `None` in the deadzone. `Anchored` is
/// the caller's.
pub fn rudder_torque(reversing: bool, steering: f32, steering_scale: f32, velocity: V3, forward: V3, max_velocity: f32) -> Option<f32> {
    if rudder_in_deadzone(steering) {
        return None;
    }
    let turn = f64::from(if reversing { steering } else { -steering }) * f64::from(steering_scale);
    let speed = (f64::from(dot(velocity, forward)) / f64::from(max_velocity)) as f32;
    let share = if sqr_magnitude(velocity) < 0.1 { ADRIFT } else { clamp(speed, LEAST, 1.0) };
    Some((f64::from(turn as f32) * f64::from(share) * 3.0) as f32)
}

/// `Mathf.Clamp`: NaN passes.
fn clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AHEAD: V3 = [0.0, 0.0, 1.0];

    #[test]
    fn the_rudder_turns_against_the_steering_and_with_it_astern() {
        let torque = |reversing, v| rudder_torque(reversing, 1.0, 0.1, [0.0, 0.0, v], AHEAD, 15.0).unwrap_or(f32::NAN);
        assert!(torque(false, 15.0) < -0.29 && torque(false, 15.0) > -0.31);
        assert_eq!(torque(true, 15.0), -torque(false, 15.0));
        assert_eq!(torque(false, 9.0), torque(false, 1.0), "0.6 of it at least");
        assert_eq!(torque(false, 0.3), (f64::from(-0.1f32) * f64::from(0.3f32) * 3.0) as f32, "hardly moving");
    }

    #[test]
    fn a_centred_wheel_turns_nothing() {
        assert_eq!(rudder_torque(false, 0.019, 0.1, [0.0; 3], AHEAD, 15.0), None);
        assert!(rudder_torque(false, -0.02, 0.1, [0.0; 3], AHEAD, 15.0).is_some());
    }
}
