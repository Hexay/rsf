//! A drone's motors: the input toward its target (`steer`, each frame) and the forces it gives (`push`, each fixed step).
//! Read of `Drone` for the delivery drone's prefab: no grounding, no kill in water or terrain, no player check, no pilot,
//! and no collider, so no collision ever stops the motors (`lastCollision`) or hurts it.

use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::mathf;
use rsf_unity::unity::native::from_to_rotation_q;
use rsf_unity::unity::transform::{Local, inverse_transform_direction, transform_direction};
use rsf_unity::unity::{self, add_v, magnitude, scale_v, sub_v};

/// `-1f * Physics.gravity.y`
const HOLD: f32 = 9.81;

/// `DroneInputState`
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    pub movement: Vec3,
    pub throttle: f32,
    pub yaw: f32,
}

/// The Rigidbody the motors push.
pub trait DroneBody {
    fn linear_velocity(&self) -> Vec3;
    fn angular_velocity(&self) -> Vec3;
    /// `AddForce(f, ForceMode.Acceleration)`
    fn accelerate(&mut self, f: Vec3);
    /// `AddTorque(t, ForceMode.Acceleration)`
    fn spin(&mut self, t: Vec3);
}

/// The prefab's own numbers, `Drone`'s and `HotAirBalloon`'s convars.
#[derive(Debug, Clone, Copy)]
pub struct Motors {
    pub altitude: f32,
    pub movement: f32,
    pub yaw_speed: f32,
    pub upright_speed: f32,
    pub upright_prediction: f32,
    pub upright_dot: f32,
    pub lean_weight: f32,
    pub lean_max_velocity: f32,
    pub service_ceiling: f32,
    pub minimum_terrain: f32,
}

fn wide(v: f32) -> f64 {
    f64::from(v)
}

/// port: Vector3Ex.ToDirectionAndMagnitude
#[crate::probe::hit]
pub fn to_direction_and_magnitude(v: Vec3) -> (Vec3, f32) {
    let m = magnitude(v);
    (if wide(m) > 0.0001 { unity::div_v(v, m) } else { Vec3::ZERO }, m)
}

/// Gotcha: `q` is the transform's own, not `local(p, q)`: storing it a second time moves its last bits.
fn node((position, rotation): (Vec3, Quat)) -> [Local; 1] {
    [Local { position, rotation, scale: Vec3::ONE }]
}

/// port: Drone.Update_Server's input: the one from the pose toward `target`, over ground at `height`, in a frame of `dt`.
#[crate::probe::hit]
pub fn steer(target: Vec3, velocity: Vec3, (at, q): (Vec3, Quat), height: f32, dt: f32) -> Input {
    let goal = sub_v(target, scale_v(velocity, 0.5));
    let (direction, distance) = to_direction_and_magnitude(v3(goal.x - at.x, 0.0, goal.z - at.z));
    let mut input = Input::default();
    if wide(at.y) - wide(height) > 1.0 {
        input.movement = scale_v(inverse_transform_direction(&node((at, q)), direction), mathf::clamp01(distance));
        if distance > 0.5 {
            let y = unity::euler_angles(q).y;
            let to = unity::euler_angles(from_to_rotation_q(v3(0.0, 0.0, 1.0), direction)).y;
            input.yaw = mathf::clamp(mathf::lerp_angle(y, to, dt) - y, -2.0, 2.0);
        }
    }
    input.throttle = mathf::clamp(goal.y - at.y, -1.0, 1.0);
    input
}

/// port: Drone.FixedUpdate's motors
#[crate::probe::hit]
pub fn push(body: &mut impl DroneBody, k: &Motors, i: &Input, pose: (Vec3, Quat), avg_terrain: &mut f32, (terrain, dt): (f32, f32)) {
    let node = node(pose);
    let movement = transform_direction(&node, i.movement);
    let velocity = body.linear_velocity();
    let (direction, speed) = to_direction_and_magnitude(v3(velocity.x, 0.0, velocity.z));
    let lean = mathf::clamp01(speed / k.lean_max_velocity);
    let toward = if mathf::approximately(unity::sqr_magnitude(movement), 0.0) { scale_v(direction, 0.0 - lean) } else { movement };
    let wanted = unity::normalized_v(add_v(Vec3::UP, scale_v(scale_v(toward, k.lean_weight), lean)));
    let up = unity::rotate(pose.1, Vec3::UP);
    let upright = mathf::max(unity::dot_v(wanted, up), 0.0);

    *avg_terrain = mathf::lerp(*avg_terrain, mathf::max(k.minimum_terrain, terrain), dt);
    let ceiling = wide(*avg_terrain) + wide(k.service_ceiling);
    let thin = 1.0 - mathf::inverse_lerp((ceiling - 30.0) as f32, ceiling as f32, pose.0.y);
    let climb = scale_v(up, i.throttle * k.altitude);
    let force = add_v(scale_v(add_v(scale_v(up, HOLD), climb), thin), scale_v(movement, k.movement));
    body.accelerate(scale_v(force, upright));

    let turn = transform_direction(&node, v3(0.0, i.yaw * k.yaw_speed, 0.0));
    let ahead = unity::rotate(unity::euler(scale_v(body.angular_velocity(), k.upright_prediction)), up);
    let right = scale_v(unity::cross_v(ahead, wanted), k.upright_speed);
    let steady = if upright < k.upright_dot { 0.0 } else { upright };
    let torque = add_v(scale_v(turn, upright), scale_v(right, steady));
    body.spin(scale_v(torque, upright));
}
