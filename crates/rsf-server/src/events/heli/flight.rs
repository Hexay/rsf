//! PatrolHelicopterAI's flight: `MoveToDestination` (lerped heading and throttle, terrain/water
//! pushback, wind) and `UpdateRotation` move the transform directly each frame; the destination
//! and facing setters the states call.

use bevy_ecs::prelude::*;
use rsf_physics::layers::{bit, layer};
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::PatrolHeli;
use super::data::HeliData;
use crate::entity::Transform;
use crate::entity::bounds::StoredRotation;
use crate::item_physics::net_position::PositionTick;
use crate::math::mathf::{clamp01, lerp_exact, min};
use crate::math::unity::{self, look_rotation};

pub const UP: PVec3 = v3(0.0, 1.0, 0.0);

fn wide(v: f32) -> f64 {
    f64::from(v)
}

/// `Vector3.Lerp` (t clamped; wide per component).
pub fn lerp_v(a: PVec3, b: PVec3, t: f32) -> PVec3 {
    v3(lerp_exact(a.x, b.x, t), lerp_exact(a.y, b.y, t), lerp_exact(a.z, b.z, t))
}

/// `Vector3.Distance`
pub fn distance(a: PVec3, b: PVec3) -> f32 {
    unity::magnitude(a - b)
}

/// `Vector3Ex.Distance2D` — `Mathf.Sqrt` narrows its argument.
pub fn distance_2d(a: PVec3, b: PVec3) -> f32 {
    let (x, z) = (a.x - b.x, a.z - b.z);
    wide((wide(x) * wide(x) + wide(z) * wide(z)) as f32).sqrt() as f32
}

fn dt(world: &World) -> f32 {
    world.resource::<crate::sim::SimTime>().delta
}

/// The heli's pose into its transform, marked for the position tick. `h.rot` is already the stored
/// quaternion (`set_rotation`); storing again is not idempotent (ulps in `rot`). An unchanged
/// rotation keeps its Euler angles (a restored save's are vanilla's `eulerAngles`).
pub fn write_pose(world: &mut World, e: Entity, h: &PatrolHeli) {
    let held = world.get::<Transform>(e).map(|t| t.rotation).filter(|_| crate::entity::bounds::rotation_of(world, e) == h.rot);
    let stored = StoredRotation { q: h.rot, euler: held.unwrap_or_else(|| unity::euler_angles(h.rot).into()) };
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = h.pos.into();
        tf.rotation = stored.euler;
    }
    if let Some(mut t) = world.get_mut::<PositionTick>(e) {
        t.changed = true;
    }
    world.entity_mut(e).insert(stored);
}

pub use super::parent::{set_position, set_rotation};

/// port: PatrolHelicopterAI.GetThrottleForDistance
#[crate::probe::hit(host = true)]
pub fn throttle_for_distance(dist_to_target: f32) -> f32 {
    let d = dist_to_target;
    if d >= 75.0 {
        1.0
    } else if d >= 50.0 {
        0.75
    } else if d >= 25.0 {
        0.33
    } else if d >= 5.0 {
        0.05
    } else {
        (wide(0.05) * (1.0 - wide(d) / 5.0)) as f32
    }
}

/// port: PatrolHelicopterAI.SetIdealRotation (`override` −1: by move speed).
#[crate::probe::hit]
pub fn set_ideal_rotation(world: &World, h: &mut PatrolHeli, new_target_rot: Quat, rotation_speed_override: f32) {
    let max_speed = world.resource::<HeliData>().params.max_speed;
    let o = rotation_speed_override;
    let num = if o == -1.0 { clamp01((wide(h.move_speed) / (wide(max_speed) * 0.5)) as f32) } else { o };
    h.rotation_speed = num * h.max_rotation_speed;
    h.target_rotation = new_target_rot;
}

/// port: PatrolHelicopterAI.GetYawRotationTo
#[crate::probe::hit]
pub fn yaw_rotation_to(h: &PatrolHeli, target_dest: PVec3) -> Quat {
    let n = unity::normalized_v(v3(target_dest.x, 0.0, target_dest.z) - v3(h.pos.x, 0.0, h.pos.z));
    if unity::eq_v(n, PVec3::ZERO) { Quat::IDENTITY } else { look_rotation(n, UP) }
}

/// port: PatrolHelicopterAI.SetTargetDestination
#[crate::probe::hit]
pub fn set_target_destination(world: &World, h: &mut PatrolHeli, target_dest: PVec3, min_dist: f32, min_dist_for_facing_rotation: f32) {
    h.destination = target_dest;
    h.destination_min_dist = min_dist;
    let num = distance(target_dest, h.pos);
    if num > min_dist_for_facing_rotation && !h.has_aim_target {
        let q = yaw_rotation_to(h, h.destination);
        set_ideal_rotation(world, h, q, -1.0);
    }
    h.target_throttle_speed = throttle_for_distance(num);
}

/// port: PatrolHelicopterAI.AtDestination
#[crate::probe::hit]
pub fn at_destination(h: &PatrolHeli) -> bool {
    distance_2d(h.pos, h.destination) < h.destination_min_dist
}

/// port: PatrolHelicopterAI.AtRotation
#[crate::probe::hit]
pub fn at_rotation(h: &PatrolHeli) -> bool {
    unity::angle(h.rot, h.target_rotation) <= 8.0
}

/// port: PatrolHelicopterAI.MoveToDestination
#[crate::probe::hit]
pub fn move_to_destination(world: &World, h: &mut PatrolHeli) {
    let p = &world.resource::<HeliData>().params;
    let dt = dt(world);
    let dir = lerp_v(h.last_move_dir, unity::normalized_v(h.destination - h.pos), dt / p.course_adjust_lerp_time);
    h.last_move_dir = dir;
    h.throttle_speed = lerp_exact(h.throttle_speed, h.target_throttle_speed, dt / 3.0);
    let num = h.throttle_speed * p.max_speed;
    terrain_pushback(world, h);
    let wind = p.wind_vec * p.wind_force * dt;
    let step = dir * num * dt;
    set_position(h, h.pos + (step + wind));
    let speed = distance(h.last_pos, h.pos) / dt;
    h.move_speed = lerp_exact(h.move_speed, speed, dt * 2.0);
    h.last_pos = h.pos;
}

/// `Physics.SphereCast(new Ray(origin, dir), radius, out hit, max, mask)`: the hit distance. A
/// zero direction or a non-positive distance never hits.
pub(crate) fn sphere_cast(world: &World, origin: PVec3, dir: PVec3, radius: f32, max: f32, mask: i32) -> Option<rsf_physics::Hit> {
    let dir = rsf_physics::math::unity::normalized_managed(dir);
    if dir == PVec3::ZERO || max <= 0.0 {
        return None;
    }
    let phys = world.get_resource::<crate::physics::Physics>()?;
    phys.world.spherecast(origin, dir, radius, max, &rsf_physics::QueryFilter::mask(mask))
}

/// port: PatrolHelicopterAI.TerrainPushback
#[crate::probe::hit]
pub fn terrain_pushback(world: &World, h: &mut PatrolHeli) {
    if h.state == super::State::Death && !h.force_terrain_pushback {
        return;
    }
    let p = &world.resource::<HeliData>().params;
    let mask = bit(layer::TERRAIN) | bit(layer::WORLD) | bit(layer::CONSTRUCTION);
    let origin = h.pos + v3(0.0, 2.0, 0.0);
    let to_dest = unity::normalized_v(h.destination - origin);
    let b = distance(h.destination, h.pos);
    let radius = 5.0f32;
    let mut push = PVec3::ZERO;
    let num2 = min(100.0, b);
    if let Some(hit) = sphere_cast(world, origin, to_dest, radius, num2 - radius * 0.5, mask) {
        let num3 = (1.0 - wide(hit.distance) / wide(num2)) as f32;
        push = UP * (p.terrain_push_force * num3);
    }
    let num5 = min(10.0, b);
    if let Some(hit) = sphere_cast(world, origin, h.last_move_dir, radius, num5 - radius * 0.5, mask) {
        let num6 = (1.0 - wide(hit.distance) / wide(num5)) as f32;
        let num7 = p.obstacle_push_force * num6;
        push = push + h.last_move_dir * num7 * -1.0;
        push = push + UP * num7;
    }
    let num8 = 10.0f32;
    if let Some(distance) = super::water::trace_down(world, origin, radius, num8 - radius * 0.5) {
        let num9 = (1.0 - wide(distance) / wide(num8)) as f32;
        push = push + UP * (p.obstacle_push_force * num9);
    }
    let dt = dt(world);
    h.push_vec = lerp_v(h.push_vec, push, dt);
    set_position(h, h.pos + h.push_vec * dt);
}

/// port: PatrolHelicopterAI.UpdateRotation
#[crate::probe::hit]
pub fn update_rotation(world: &World, h: &mut PatrolHeli) {
    if h.has_aim_target {
        let flat = unity::normalized_v(v3(h.aim_target.x, 0.0, h.aim_target.z) - v3(h.pos.x, 0.0, h.pos.z));
        let side = flat.cross(UP);
        h.target_rotation = if !h.aim_door_side {
            look_rotation(flat, UP)
        } else {
            let right = unity::rotate(h.rot, v3(1.0, 0.0, 0.0));
            let (num, num2) = (unity::angle_v(flat, right), unity::angle_v(flat, -right));
            look_rotation(if num < num2 { side } else { -side }, UP)
        };
    }
    let dt = dt(world);
    h.rotation_speed = lerp_exact(h.rotation_speed, h.max_rotation_speed, dt / 2.0);
    let q = unity::lerp(h.rot, h.target_rotation, h.rotation_speed * dt);
    set_rotation(h, q);
}
