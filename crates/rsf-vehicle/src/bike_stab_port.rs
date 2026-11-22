//! `Bike`'s PD stabilisers and physics tick (Bike.cs; split from bike_port for size). Breadth
//! pass: unwired. Float expressions evaluate in double and round at the store (Mono).

use rsf_unity::arr::{angle, arr4, cross, magnitude, rotate, scale, vec3};
use rsf_unity::mathf::clamp01;
use rsf_unity::unity::angle_axis;

use crate::bike_port::{BikeStab, BikeTune, duck_input, sprint_input};
use crate::ground_parts::angle_difference;
use crate::math::V3;

pub trait BikeBodyEnv {
    /// `transform.localEulerAngles`
    fn local_euler_angles(&mut self, ent: u64) -> V3;
    /// `rigidBody.AddRelativeTorque(t, VelocityChange)` (`velocity_change`) or `ForceMode.Force`.
    fn add_relative_torque(&mut self, ent: u64, t: V3, velocity_change: bool);
    fn is_kinematic(&mut self, ent: u64) -> bool;
    /// `carPhysics.IsGrounded()`
    fn grounded(&mut self, ent: u64) -> bool;
    /// `Bike.PDDirectionStab()` (ground_parts.rs `bike_pd_direction_stab`).
    fn pd_direction_stab(&mut self, ent: u64);
    /// `duplicateSidecarCapsule.SetPositionAndRotation(realSidecarCapsule…)`
    fn sync_sidecar_capsule(&mut self, ent: u64);
    /// `Physics.Raycast(transform.position, down, 10, 1218511105, Ignore)`: the hit normal.
    fn raycast_down_normal(&mut self, ent: u64) -> Option<V3>;
    fn right(&mut self, ent: u64) -> V3;
    fn up(&mut self, ent: u64) -> V3;
    fn angular_velocity(&mut self, ent: u64) -> V3;
    /// `rigidBody.transform.InverseTransformDirection(v)`
    fn inverse_transform_direction(&mut self, ent: u64, v: V3) -> V3;
}

fn signed_euler(a: f32) -> f32 {
    if a > 180.0 { (a as f64 - 360.0) as f32 } else { a }
}

/// port: Bike.PDPitchStab
pub fn pd_pitch_stab(env: &mut dyn BikeBodyEnv, ent: u64, tune: &BikeTune, s: &mut BikeStab, fixed_dt: f32) {
    let num = signed_euler(env.local_euler_angles(ent)[0]);
    let num2 = -num;
    let num3 = num2;
    let num4 = ((num2 as f64 - s.prev_pitch_stab_error as f64) / fixed_dt as f64) as f32;
    let x = (tune.pitch_stab_p as f64 * num3 as f64 + tune.pitch_stab_d as f64 * num4 as f64) as f32;
    env.add_relative_torque(ent, [x, 0.0, 0.0], true);
    s.prev_pitch_stab_error = num2;
}

/// port: Bike.PDRollStab — `steer_angle` is `SteerAngle`.
pub fn pd_roll_stab(env: &mut dyn BikeBodyEnv, ent: u64, tune: &BikeTune, s: &mut BikeStab, speed: f32, steer_angle: f32, fixed_dt: f32) {
    let num = if speed >= 0.0 { speed } else { (-(speed as f64) * 0.33) as f32 };
    let c = clamp01((num as f64 / tune.max_lean_speed as f64) as f32);
    let mut num2 = (0.0 - steer_angle as f64 / tune.max_steer_angle as f64 * c as f64) as f32;
    num2 = if num2.partial_cmp(&0.0) != Some(std::cmp::Ordering::Less) { (num2 as f64 * tune.left_max_lean as f64) as f32 } else { (num2 as f64 * tune.right_max_lean as f64) as f32 };
    let num3 = signed_euler(env.local_euler_angles(ent)[2]);
    let num4 = (num2 as f64 - num3 as f64) as f32;
    let num5 = num4;
    let num6 = (0.0 - angle_difference(num3, s.prev_roll_stab_roll) as f64 / fixed_dt as f64) as f32;
    let z = (tune.two_wheel_roll_stab_p as f64 * num5 as f64 + tune.two_wheel_roll_stab_d as f64 * num6 as f64) as f32;
    env.add_relative_torque(ent, [0.0, 0.0, z], true);
    s.prev_roll_stab_error = num4;
    s.prev_roll_stab_roll = num3;
}

/// port: Bike.StabiliseSnowmobileStyle
pub fn stabilise_snowmobile_style(env: &mut dyn BikeBodyEnv, ent: u64, tune: &BikeTune) {
    let Some(hit_normal) = env.raycast_down_normal(ent) else { return };
    let mut right = env.right(ent);
    right[1] = 0.0;
    let normal = crate::math::project_on_plane(hit_normal, right);
    let num = angle(normal, [0.0, 1.0, 0.0]);
    let w = env.angular_velocity(ent);
    let ang = (magnitude(w) as f64 * 57.29578f32 as f64 * tune.many_wheel_stab_d as f64 / tune.many_wheel_stab_p as f64) as f32;
    if num <= 45.0 {
        let q = arr4(angle_axis(ang, vec3(w)));
        let up = env.up(ent);
        let direction = scale(scale(cross(rotate(q, up), normal), tune.many_wheel_stab_p), tune.many_wheel_stab_p);
        let torque = env.inverse_transform_direction(ent, direction);
        env.add_relative_torque(ent, torque, false);
    }
}

/// port: Bike.AwakeBikePhysicsTick
#[allow(clippy::too_many_arguments)]
pub fn awake_bike_physics_tick(env: &mut dyn BikeBodyEnv, ent: u64, tune: &BikeTune, s: &mut BikeStab, flags: i32, speed: f32, steer_angle: f32, fixed_dt: f32) {
    if env.is_kinematic(ent) {
        return;
    }
    let num = env.grounded(ent);
    if tune.snowmobile_driving_style {
        if !env.grounded(ent) {
            stabilise_snowmobile_style(env, ent, tune);
            pd_pitch_stab(env, ent, tune, s, fixed_dt);
        }
    } else {
        pd_pitch_stab(env, ent, tune, s, fixed_dt);
        env.pd_direction_stab(ent);
        pd_roll_stab(env, ent, tune, s, speed, steer_angle, fixed_dt);
    }
    let mut num2 = 0.0f32;
    if !num {
        let (sprint, duck) = (sprint_input(flags), duck_input(flags));
        if sprint && !duck {
            num2 = -tune.air_control_torque_power;
        } else if duck && !sprint {
            num2 = tune.air_control_torque_power;
        }
    }
    if num2 != 0.0 {
        env.add_relative_torque(ent, [num2, 0.0, 0.0], true);
    }
    if tune.has_sidecar {
        env.sync_sidecar_capsule(ent);
    }
}
