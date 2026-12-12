//! `CarPhysics`' per-wheel suspension read, local frame and tyre forces (rest of the port: `car_physics_update`).

use crate::car_physics::{CarPhysicsEnv, CarWheel, Settings, State, WheelData, w};
use crate::car_physics_update::in_slow_speed_exit_mode;
use crate::math::{V3, add, dot, inverse_lerp, lerp, move_towards, normalized, scale, sub};
use crate::terrain::Surface;
use rsf_unity::arr::{project, sqr_magnitude};
use rsf_unity::mathf::{clamp, clamp01, sign};
use rsf_unity::unity::vector2::{magnitude2, normalized2};
use rsf_unity::unity::{Vec2, structs::vec2};

/// `GamePhysics.Trace`'s mask in UpdateSuspension.
const GROUND_MASK: i32 = 1235321089;

fn v2(a: [f32; 2]) -> Vec2 {
    vec2(a[0], a[1])
}

/// port: CarPhysics.UpdateSuspension
pub fn update_suspension(env: &mut dyn CarPhysicsEnv, wd: &mut WheelData, i: usize) {
    let hit = env.ground_hit(i);
    wd.is_grounded = hit.is_some();
    wd.hit = hit.unwrap_or_default();
    wd.origin = env.wheel_origin(i);
    if wd.is_grounded {
        let (radius, dist, _, _) = env.wheel_geometry(i);
        let dir = normalized(scale(env.wheel_up(i), -1.0));
        if let Some((p, n)) = env.trace(wd.origin, dir, dist + radius, GROUND_MASK) {
            wd.hit.point = p;
            wd.hit.normal = n;
        }
        if wd.hit.force < 0.0 {
            wd.hit.force = 0.0;
        }
        wd.downforce = wd.hit.force;
    } else {
        wd.downforce = 0.0;
    }
}

/// port: CarPhysics.AdjustHitForces
pub fn adjust_hit_forces(wheels: &mut [WheelData], grounded: i32, neutral_force_per_wheel: f32) {
    let num = (w(neutral_force_per_wheel) * 0.25) as f32;
    for i in 0..wheels.len() {
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !wheels[i].is_grounded || !(wheels[i].downforce < num) {
            continue;
        }
        if grounded == 1 {
            wheels[i].downforce = num;
            continue;
        }
        let a = ((w(num) - w(wheels[i].downforce)) / f64::from(grounded - 1)) as f32;
        wheels[i].downforce = num;
        for other in wheels.iter_mut() {
            if other.is_grounded && other.downforce > num {
                other.downforce -= rsf_unity::mathf::min(a, (w(other.downforce) - w(num)) as f32);
            }
        }
    }
}

/// port: CarPhysics.UpdateLocalFrame
pub fn update_local_frame(env: &mut dyn CarPhysicsEnv, wd: &mut WheelData, i: usize, dt: f32) {
    if !wd.is_grounded {
        let (radius, dist, _, _) = env.wheel_geometry(i);
        let up = env.wheel_up(i);
        wd.hit.point = sub(wd.origin, scale(up, dist + radius));
        wd.hit.normal = up;
    }
    let pv = env.point_velocity(wd.hit.point);
    wd.velocity = sub(pv, project(pv, wd.hit.normal));
    wd.local_velocity[1] = dot(wd.hit.forward_dir, wd.velocity);
    wd.local_velocity[0] = dot(wd.hit.sideways_dir, wd.velocity);
    if !wd.is_grounded {
        wd.local_rig_force = [0.0; 2];
        return;
    }
    let num = inverse_lerp(1.0, 0.25, sqr_magnitude(wd.velocity));
    let mut zero = [0.0f32; 2];
    if num > 0.0 {
        let num2 = dot([0.0, 1.0, 0.0], wd.hit.normal);
        let rhs: V3 = if num2 > 1e-6 {
            let vector = [0.0, wd.downforce / num2, 0.0];
            sub(vector, project(vector, wd.hit.normal))
        } else {
            [0.0, 100000.0, 0.0]
        };
        zero[1] = dot(wd.hit.forward_dir, rhs);
        zero[0] = dot(wd.hit.sideways_dir, rhs);
        zero = [zero[0] * num, zero[1] * num];
    }
    let (_, _, _, sprung) = env.wheel_geometry(i);
    let g = env.gravity_y();
    let k = (0.0 - w(clamp((w(wd.downforce) / (0.0 - w(g))) as f32, 0.0, sprung)) * 0.5) as f32;
    let vector2 = [wd.local_velocity[0] * k / dt, wd.local_velocity[1] * k / dt];
    wd.local_rig_force = [vector2[0] + zero[0], vector2[1] + zero[1]];
}

/// ComputeTyreForces' arguments past the wheel.
#[derive(Debug, Clone, Copy)]
pub struct TyreInputs {
    pub speed: f32,
    pub max_drive_force: f32,
    pub max_speed: f32,
    pub throttle: f32,
    pub brake: f32,
    pub drive_mult: f32,
    pub handbrake: bool,
}

/// port: CarPhysics.ComputeTyreForces
pub fn compute_tyre_forces(env: &mut dyn CarPhysicsEnv, s: &mut State, set: &Settings, wheel: &CarWheel, i: usize, a: TyreInputs, dt: f32) {
    let num = a.speed.abs();
    let slow_exit = in_slow_speed_exit_mode(s);
    let (tl, tr, speed_angle) = (s.tank_throttle_left, s.tank_throttle_right, s.speed_angle);
    let wd = &mut s.wheels[i];
    let locked = a.handbrake && !wd.is_front_wheel;
    wd.is_handbrake_locked = locked;
    let brake = if locked { 1.0 } else { a.brake };
    let target = if locked { set.handbrake_grip_multiplier } else { 1.0 };
    let num2 = if locked {
        set.drift_lerp_speed
    } else {
        lerp(set.drift_recovery_speed, (w(set.drift_recovery_speed) * w(0.15)) as f32, inverse_lerp(0.0, 10.0, num))
    };
    wd.handbrake_grip_current = move_towards(wd.handbrake_grip_current, target, (w(dt) * w(num2)) as f32);
    let mut throttle = a.throttle;
    if set.tank_steering && brake == 0.0 {
        throttle = if wd.is_left_wheel { tl } else { tr };
    }
    let num3 = if wheel.power_wheel { throttle } else { 0.0 };
    wd.has_throttle_input = num3 != 0.0;
    let mut num4 = set.max_drive_slip;
    if sign(num3) != sign(wd.local_velocity[1]) {
        num4 = (w(num4) - w(wd.local_velocity[1]) * w(sign(num3))) as f32;
    }
    let num5 = num3.abs();
    let rr = w(set.rolling_resistance);
    let mut num6 = (0.0 - rr + w(num5) * (1.0 + rr) - w(brake) * (1.0 - rr)) as f32;
    if slow_exit || num6 < 0.0 || a.max_drive_force == 0.0 {
        num6 = -num6;
        wd.is_braking = true;
    } else {
        num6 = (w(num6) * w(sign(num3))) as f32;
        wd.is_braking = false;
    }
    let (radius, _, _, _) = env.wheel_geometry(i);
    let num8 = if wd.is_braking {
        let bfm = w(set.brake_force_multiplier);
        let mut num7 = clamp((w(env.max_forward_speed()) * bfm) as f32, (10.0 * bfm) as f32, (50.0 * bfm) as f32);
        num7 = (w(num7) + w(env.mass()) * 1.5) as f32;
        if locked {
            let t2 = inverse_lerp(20.0, 60.0, speed_angle.abs());
            num7 = (w(num7) * w(lerp(1.0, 0.4, t2))) as f32;
        }
        (w(num6) * w(num7)) as f32
    } else {
        compute_drive_force(env, set, a.speed, num, (w(num6) * w(a.max_drive_force)) as f32, a.max_drive_force, a.max_speed, a.drive_mult)
    };
    let wd = &mut s.wheels[i];
    if wd.is_grounded {
        wd.tyre_slip[0] = wd.local_velocity[0];
        wd.tyre_slip[1] = (w(wd.local_velocity[1]) - w(wd.angular_velocity) * w(radius)) as f32;
        let grip = match env.on_surface() {
            Surface::Road => 1.0,
            Surface::Ice => 0.25,
            Surface::Frictionless => 0.0,
            _ => 0.75,
        };
        let mut num10 = (w(wheel.tyre_friction) * w(wd.downforce) * grip) as f32;
        if num > 1.5 && env.handbrake_car() {
            let b = if wd.is_front_wheel { lerp(set.front_traction, 0.35, inverse_lerp(10.0, 16.0, num)) } else { set.rear_traction };
            num10 = (w(num10) * w(lerp(1.0, b, inverse_lerp(65.0, 160.0, speed_angle.abs())))) as f32;
        }
        let mut num11 = 0.0f32;
        if !wd.is_braking {
            let p = ((w(num8) * w(wd.tyre_slip[0])) as f32).abs();
            num11 = rsf_unity::mathf::min((w(p) / w(num10)) as f32, num4);
            if num8 != 0.0 && num11 < 0.1 {
                num11 = 0.1;
            }
        }
        if wd.tyre_slip[1].abs() < num11 {
            wd.tyre_slip[1] = (w(num11) * w(sign(wd.tyre_slip[1]))) as f32;
        }
        let n = normalized2(v2(wd.tyre_slip));
        let vector = [(-num10 * n.x).abs() * 1.5, (-num10 * n.y).abs()];
        let vector = [vector[0] * wd.handbrake_grip_current, vector[1]];
        wd.tyre_force[0] = clamp(wd.local_rig_force[0], -vector[0], vector[0]);
        wd.tyre_force[1] = if wd.is_braking {
            let num12 = vector[1].min(num8);
            clamp(wd.local_rig_force[1], -num12, num12)
        } else {
            clamp(num8, -vector[1], vector[1])
        };
        let num13 = if locked {
            -wd.local_velocity[1]
        } else if wd.is_braking {
            0.0
        } else {
            let k = clamp01(((w(num8.abs()) - w(wd.tyre_force[1].abs())) / w(set.drive_force_to_max_slip)) as f32);
            (w(k) * w(num4) * w(sign(num8))) as f32
        };
        wd.angular_velocity = ((w(wd.local_velocity[1]) + w(num13)) / w(radius)) as f32;
    } else {
        wd.tyre_slip = [0.0; 2];
        wd.tyre_force = [0.0; 2];
        if num3 > 0.0 {
            wd.angular_velocity = (w(wd.angular_velocity) + 50.0 * w(num3)) as f32;
        } else {
            wd.angular_velocity -= 10.0;
        }
        wd.angular_velocity = (w(wd.angular_velocity) - 50.0 * w(brake)) as f32;
        wd.angular_velocity = clamp(wd.angular_velocity, 0.0, (w(a.max_speed) / w(radius)) as f32);
    }
}

/// port: CarPhysics.ComputeDriveForce
#[allow(clippy::too_many_arguments)]
fn compute_drive_force(env: &mut dyn CarPhysicsEnv, set: &Settings, speed: f32, abs_speed: f32, demanded: f32, mut max_force: f32, max_forward_speed: f32, mult: f32) -> f32 {
    let num = if speed >= 0.0 { max_forward_speed } else { (w(max_forward_speed) * w(set.reverse_percent_speed)) as f32 };
    if abs_speed < num {
        if (speed >= 0.0 || demanded <= 0.0) && (speed <= 0.0 || demanded >= 0.0) {
            max_force = (w(env.adjusted_drive_force(abs_speed, max_forward_speed)) * w(mult)) as f32;
        }
        return clamp(demanded, -max_force, max_force);
    }
    let m = rsf_unity::mathf::max((1.0 - w(abs_speed) / w(num)) as f32, -1.0);
    let mut num2 = (w(max_force) * w(m) * w(sign(speed))) as f32;
    if (speed < 0.0 && demanded > 0.0) || (speed > 0.0 && demanded < 0.0) {
        num2 = clamp((w(num2) + w(demanded)) as f32, -max_force, max_force);
    }
    num2
}

/// port: CarPhysics.ApplyTyreForces
pub fn apply_tyre_forces(env: &mut dyn CarPhysicsEnv, s: &State, set: &Settings, wheel: &CarWheel, i: usize) {
    let wd = &s.wheels[i];
    if !wd.is_grounded {
        return;
    }
    let force = scale(wd.hit.forward_dir, wd.tyre_force[1]);
    let force2 = scale(wd.hit.sideways_dir, wd.tyre_force[0]);
    let app = sideways_force_app_point(env, s, set, wheel, i);
    env.add_force_at_position(force, wd.hit.point);
    env.add_force_at_position(force2, app);
}

/// port: CarPhysics.GetSidewaysForceAppPoint
fn sideways_force_app_point(env: &mut dyn CarPhysicsEnv, s: &State, set: &Settings, wheel: &CarWheel, i: usize) -> V3 {
    let wd = &s.wheels[i];
    let mut result = add(wd.hit.point, scale(scale(env.wheel_up(i), set.anti_roll), wd.force_distance));
    let num = if wheel.steer_wheel { s.steer_angle } else { 0.0 };
    if num != 0.0 && sign(num) != sign(wd.tyre_slip[0]) {
        let f = scale(scale(env.wheel_forward(i), s.mid_wheel_pos), (w(set.handling_bias) - 0.5) as f32);
        result = add(result, f);
    }
    result
}

/// port: CarPhysics.ComputeOverallForces
pub fn compute_overall_forces(s: &mut State, wheels: &[CarWheel]) {
    s.drive_wheel_velocity = 0.0;
    s.drive_wheel_slip = 0.0;
    let (mut n, mut n2) = (0, 0);
    for (wd, wheel) in s.wheels.iter().zip(wheels) {
        if !wheel.power_wheel {
            continue;
        }
        if !wd.is_handbrake_locked {
            s.drive_wheel_velocity += wd.angular_velocity;
            n += 1;
        }
        if wd.is_grounded {
            s.drive_wheel_slip += combined_slip(wd.local_velocity, wd.tyre_slip);
        }
        n2 += 1;
    }
    if n > 0 {
        s.drive_wheel_velocity = (w(s.drive_wheel_velocity) / f64::from(n)) as f32;
    }
    if n2 > 0 {
        s.drive_wheel_slip = (w(s.drive_wheel_slip) / f64::from(n2)) as f32;
    }
}

/// port: CarPhysics.ComputeCombinedSlip
fn combined_slip(local_velocity: [f32; 2], tyre_slip: [f32; 2]) -> f32 {
    let m = magnitude2(v2(local_velocity));
    if m > 0.01 {
        let num = (w(tyre_slip[0]) * w(local_velocity[0]) / w(m)) as f32;
        let y = tyre_slip[1];
        return (w(num) * w(num) + w(y) * w(y)).sqrt() as f32;
    }
    magnitude2(v2(tyre_slip))
}

/// port: CarPhysics.ComputeTankSteeringThrottle
pub fn compute_tank_steering_throttle(s: &mut State, throttle: f32, steer: f32, speed: f32) {
    s.tank_throttle_left = throttle;
    s.tank_throttle_right = throttle;
    let inv = tank_steer_invert(throttle, speed);
    if throttle == 0.0 {
        s.tank_throttle_left = -steer;
        s.tank_throttle_right = steer;
    } else if steer > 0.0 {
        s.tank_throttle_left = lerp(throttle, -inv, steer);
        s.tank_throttle_right = lerp(throttle, inv, steer);
    } else if steer < 0.0 {
        s.tank_throttle_left = lerp(throttle, inv, -steer);
        s.tank_throttle_right = lerp(throttle, -inv, -steer);
    }
}

/// port: CarPhysics.GetTankSteerInvert
fn tank_steer_invert(throttle: f32, speed: f32) -> f32 {
    if (throttle < 0.0 && speed < 1.75) || (throttle == 0.0 && speed < -1.0) || speed < -1.0 { -1.0 } else { 1.0 }
}
