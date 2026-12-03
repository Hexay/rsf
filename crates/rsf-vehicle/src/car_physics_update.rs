//! `CarPhysics.FixedUpdate` and steering (types and env: `car_physics`; tyres: `car_tyres`).

use crate::car_physics::{CarPhysicsEnv, CarWheel, Settings, State, WheelData, WheelHit, w};
use crate::car_tyres;
use crate::math::{dot, inverse_lerp, lerp, magnitude, move_towards};
use crate::terrain::Surface;
use rsf_unity::arr::angle;
use rsf_unity::mathf::{clamp, max, sign};

/// port: CarPhysics..ctor — `now` is `Time.realtimeSinceStartup`; `mid_wheel_pos` is `GetWheelsMidPos()`.
pub fn new(env: &mut dyn CarPhysicsEnv, wheels: usize, mid_wheel_pos: f32, now: f32) -> State {
    let mut s = State { was_sleeping: true, prev_local_com: env.center_of_mass(), mid_wheel_pos, last_moving_time: now, ..State::default() };
    for i in 0..wheels {
        let at = env.wheel_position(i);
        let local = env.inverse_transform_point(at);
        s.wheels.push(WheelData {
            is_grounded: false,
            downforce: 0.0,
            force_distance: wheel_force_distance(env, i),
            hit: WheelHit::default(),
            local_rig_force: [0.0; 2],
            local_velocity: [0.0; 2],
            angular_velocity: 0.0,
            origin: [0.0; 3],
            tyre_force: [0.0; 2],
            tyre_slip: [0.0; 2],
            velocity: [0.0; 3],
            is_braking: false,
            has_throttle_input: false,
            is_front_wheel: local[2] > 0.0,
            is_left_wheel: local[0] < 0.0,
            handbrake_grip_current: 1.0,
            is_handbrake_locked: false,
        });
    }
    s
}

/// port: CarPhysics.GetWheelForceDistance
fn wheel_force_distance(env: &mut dyn CarPhysicsEnv, i: usize) -> f32 {
    let com_y = env.center_of_mass()[1];
    let at = env.wheel_position(i);
    let local_y = env.inverse_transform_point(at)[1];
    let (radius, dist, target, _) = env.wheel_geometry(i);
    (w(com_y) - w(local_y) + w(radius) + (1.0 - w(target)) * w(dist)) as f32
}

/// port: CarPhysics.get_InSlowSpeedExitMode
pub fn in_slow_speed_exit_mode(s: &State) -> bool {
    !s.has_driver && s.slow_speed_exit_flag
}

/// port: CarPhysics.FixedUpdate
pub fn fixed_update(env: &mut dyn CarPhysicsEnv, s: &mut State, set: &Settings, wheels: &[CarWheel], dt: f32, speed: f32) {
    if !crate::math::eq(env.center_of_mass(), s.prev_local_com) {
        com_changed(env, s);
    }
    let num = speed.abs();
    s.has_driver = env.has_driver();
    if !s.has_driver && s.had_driver {
        if num <= 4.0 {
            s.slow_speed_exit_flag = true;
        }
    } else if s.has_driver && !s.had_driver {
        s.slow_speed_exit_flag = false;
    }
    if (s.has_driver || !set.can_sleep) && env.is_sleeping() {
        env.wake_up();
        if set.kinematic_while_asleep {
            env.set_kinematic(false);
        }
    }
    if env.is_sleeping() {
        s.was_sleeping = true;
    } else {
        if (s.was_sleeping && !env.is_kinematic()) || num > 0.25 || magnitude(env.angular_velocity()).abs() > 0.25 {
            s.last_moving_time = env.time();
        }
        let mut sleep = set.can_sleep && !s.has_driver && w(env.time()) > w(s.last_moving_time) + 10.0;
        if sleep && env.parent_is_vehicle() {
            sleep = false;
        }
        if sleep {
            let disable = env.disable_wheels_when_sleeping();
            for i in 0..s.wheels.len() {
                env.set_wheel_torques(i, 0.0, 0.0, Some(0.0));
                if disable {
                    env.set_wheel_enabled(i, false);
                }
            }
            env.sleep();
            if set.kinematic_while_asleep {
                env.set_kinematic(true);
            }
        } else {
            drive(env, s, set, wheels, dt, speed, num);
        }
        s.was_sleeping = false;
    }
    s.had_driver = s.has_driver;
}

#[allow(clippy::needless_range_loop)]
fn drive(env: &mut dyn CarPhysicsEnv, s: &mut State, set: &Settings, wheels: &[CarWheel], dt: f32, speed: f32, num: f32) {
    let lv = env.linear_velocity();
    s.speed_angle = (w(angle(lv, env.forward())) * w(sign(dot(lv, env.right())))) as f32;
    let mut max_drive_force = env.max_drive_force();
    let max_forward_speed = env.max_forward_speed();
    let throttle = if env.is_on() { env.throttle_input() } else { 0.0 };
    let steer_input = env.steer_input();
    let brake = if in_slow_speed_exit_mode(s) { 1.0 } else { env.brake_input() };
    let handbrake = !set.disable_handbrakes && env.handbrake_input();
    let mut mult = 1.0f32;
    if !handbrake {
        if num < 3.0 {
            mult = 2.75;
        } else if num < 9.0 {
            mult = lerp(1.0, 2.75, inverse_lerp(9.0, 3.0, num));
        }
    }
    max_drive_force *= mult;
    compute_steer_angle(env, s, set, throttle, steer_input, dt, speed);
    if s.water_checked_at.is_none_or(|t| w(env.time()) - w(t) > 0.25) {
        let a = env.water_factor();
        let b = env.vehicle_drag_trigger().unwrap_or(0.0);
        let a2 = if throttle != 0.0 { 0.0 } else { 0.25 };
        let a3 = max(max(a, b), env.modified_drag());
        env.set_damping(max(a2, a3), max(set.base_angular_damping, (w(a3) * 0.5) as f32));
        s.water_checked_at = Some(env.time());
    }
    let mut grounded = 0;
    let mut downforce = 0.0f32;
    let pushed_long_ago = |env: &mut dyn CarPhysicsEnv| env.time_since_last_push() > 2.0 && env.on_surface() != Surface::Frictionless;
    let parked = !set.disable_handbrakes && !s.has_driver && magnitude(lv) < 2.5 && pushed_long_ago(env);
    let idle = !set.disable_handbrakes && !parked && throttle == 0.0 && num < 0.2 && pushed_long_ago(env);
    for j in 0..s.wheels.len() {
        if !env.wheel_enabled(j) {
            env.set_wheel_enabled(j, true);
        }
        let brake_torque = if parked { 10000.0 } else if idle { 1000.0 } else { 0.0 };
        let steer = wheels[j].steer_wheel.then(|| {
            if s.wheels[j].is_front_wheel { s.steer_angle } else { (w(set.rear_wheel_steer) * -w(s.steer_angle)) as f32 }
        });
        env.set_wheel_torques(j, 1e-5, brake_torque, steer);
        car_tyres::update_suspension(env, &mut s.wheels[j], j);
        if s.wheels[j].is_grounded {
            grounded += 1;
            downforce += s.wheels[j].downforce;
        }
    }
    car_tyres::adjust_hit_forces(&mut s.wheels, grounded, (w(downforce) / f64::from(grounded)) as f32);
    for k in 0..s.wheels.len() {
        car_tyres::update_local_frame(env, &mut s.wheels[k], k, dt);
        let inputs = car_tyres::TyreInputs { speed, max_drive_force, max_speed: max_forward_speed, throttle, brake, drive_mult: mult, handbrake };
        car_tyres::compute_tyre_forces(env, s, set, &wheels[k], k, inputs, dt);
        car_tyres::apply_tyre_forces(env, s, set, &wheels[k], k);
    }
    car_tyres::compute_overall_forces(s, wheels);
}

/// port: CarPhysics.IsGrounded
pub fn is_grounded(s: &State) -> bool {
    let mut n = 0;
    for wd in &s.wheels {
        if wd.is_grounded {
            n += 1;
        }
        if n >= rsf_unity::mathf::floor_to_int((w(s.wheels.len() as f32) * 0.5) as f32) {
            return true;
        }
    }
    false
}

/// port: CarPhysics.COMChanged
fn com_changed(env: &mut dyn CarPhysicsEnv, s: &mut State) {
    for i in 0..s.wheels.len() {
        s.wheels[i].force_distance = wheel_force_distance(env, i);
    }
    s.prev_local_com = env.center_of_mass();
}

/// port: CarPhysics.ComputeSteerAngle
fn compute_steer_angle(env: &mut dyn CarPhysicsEnv, s: &mut State, set: &Settings, throttle: f32, steer_input: f32, dt: f32, speed: f32) {
    if set.tank_steering {
        s.steer_angle = 0.0;
        car_tyres::compute_tank_steering_throttle(s, throttle, steer_input, speed);
        return;
    }
    let mut num = (w(set.max_steer_angle) * w(steer_input)) as f32;
    let num2 = inverse_lerp(0.0, set.min_steer_limit_speed, speed);
    if set.steering_limit {
        let a = (w(set.max_steer_angle) * w(env.steer_max_mult(speed))) as f32;
        let b = (w(set.min_steer_limit_angle) * w(env.steer_max_mult(speed))) as f32;
        let num3 = lerp(a, b, num2);
        num = clamp(num, -num3, num3);
    }
    let mut num4 = 0.0f32;
    if set.steering_assist {
        let num5 = inverse_lerp(0.1, 3.0, speed);
        num4 = (w(s.speed_angle) * w(set.steering_assist_ratio) * w(num5) * w(inverse_lerp(2.0, 3.0, s.speed_angle.abs()))) as f32;
    }
    let num6 = clamp((w(num) + w(num4)) as f32, -set.max_steer_angle, set.max_steer_angle);
    if s.steer_angle == num6 {
        s.steer_lerp_speed = 0.0;
        return;
    }
    let num7 = (w(s.steer_angle) / w(num6)).abs() as f32;
    let num8 = (1.0 - w(num2) * w(set.steer_limit_lerp_penalty)) as f32;
    let steer_speed_mod = env.steer_speed_mod();
    if (s.steer_angle == 0.0 || sign(num6) == sign(s.steer_angle)) && num6.abs() > s.steer_angle.abs() {
        let num9 = (w(s.steer_angle) / w(set.max_steer_angle)) as f32;
        let mut num10 = set.steer_min_lerp_speed;
        if steer_speed_mod {
            num10 = (w(num10) * w(1.8)) as f32;
        }
        let mut num11 = lerp((w(num10) * w(num8)) as f32, (w(set.steer_max_lerp_speed) * w(num8)) as f32, (w(num9) * w(num9)) as f32);
        if num6.abs() > s.steer_angle.abs() && num7 > 0.85 {
            num11 = lerp(num11, 0.0, num7);
        }
        if !set.retain_lerp_speed || num11 > s.steer_lerp_speed {
            s.steer_lerp_speed = num11;
        }
    } else {
        let mut num12 = set.steer_return_lerp_speed;
        if num6 != 0.0 && sign(num6) != sign(s.steer_angle) {
            num12 = (w(num12) * w(1.33)) as f32;
        }
        if steer_speed_mod {
            num12 = (w(num12) * 1.5) as f32;
        }
        s.steer_lerp_speed = (w(num12) * w(num8)) as f32;
    }
    if steer_speed_mod {
        s.steer_lerp_speed = (w(s.steer_lerp_speed) * w(1.2)) as f32;
    }
    s.steer_angle = move_towards(s.steer_angle, num6, (w(dt) * w(s.steer_lerp_speed)) as f32);
}
