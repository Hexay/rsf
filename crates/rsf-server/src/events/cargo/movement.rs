//! CargoShip.FixedUpdate: `UpdateMovement` on vanilla's 1/16 s fixed steps — the next patrol
//! node (walked backwards) or harbor node, the turn and throttle lerps, the transform moved
//! directly; FerryAvoid (oil rig) triggers steer the egress and filter the initial node.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::data::CargoData;
use super::{CargoShip, harbor, with_ship};
use crate::entity::Transform;
use crate::entity::bounds::StoredRotation;
use crate::entity::net_cached::with_query;
use crate::item_physics::net_position;
use crate::math::mathf::{clamp, inverse_lerp_exact, lerp_exact};
use crate::math::unity::{self, FORWARD, look_rotation, normalized_v, rotate};

const UP: PVec3 = v3(0.0, 1.0, 0.0);
/// `Time.fixedDeltaTime` (`Time.deltaTime` inside FixedUpdate).
pub const FIXED_DT: f32 = 0.0625;
/// The FerryAvoid casts' sphere radius.
const AVOID_RADIUS: f32 = 10.0;

fn wide(v: f32) -> f64 {
    f64::from(v)
}

fn scale(v: PVec3, k: f32) -> PVec3 {
    v3(v.x * k, v.y * k, v.z * k)
}

fn flat(v: PVec3) -> PVec3 {
    v3(v.x, 0.0, v.z)
}

/// `Vector3.Distance`
fn distance(a: PVec3, b: PVec3) -> f32 {
    unity::magnitude(a - b)
}

/// `Vector3.sqrMagnitude`
fn sqr_magnitude(v: PVec3) -> f32 {
    (wide(v.x) * wide(v.x) + wide(v.y) * wide(v.y) + wide(v.z) * wide(v.z)) as f32
}

/// The ship's pose into its transform; when it moved, its colliders follow (a rider's ground probe
/// meets the deck) and the position tick is marked.
pub fn write_pose(world: &mut World, e: Entity, s: &CargoShip) {
    // s.rot is already a stored rotation: normalizing it again moves it an ulp at times
    let stored = StoredRotation { q: s.rot, euler: unity::euler_angles(s.rot).into() };
    let moved = world.get::<StoredRotation>(e).is_none_or(|r| r.q != stored.q)
        || world.get::<Transform>(e).is_some_and(|t| PVec3::from(t.position) != s.pos);
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = s.pos.into();
        tf.rotation = stored.euler;
    }
    world.entity_mut(e).insert(stored);
    if moved {
        crate::entity::colliders::move_colliders(world, e);
        net_position::mark_changed(world, e);
        net_position::mark_carried(world, e);
    }
}

/// Every ship's `FixedUpdate`, on vanilla's fixed steps (`clocks::fixed`).
pub fn fixed_update(world: &mut World) {
    crate::clocks::fixed::each_step(world, |world, _| {
        let ships: Vec<Entity> = with_query::<(Entity, &CargoShip), (), _>(world, |q, w| q.iter(w).map(|(e, _)| e).collect());
        for e in ships {
            let kill = with_ship(world, e, |world, s| fixed_update_ship(world, e, s));
            if kill == Some(true) {
                crate::entity::kill::kill(world, e);
            }
        }
        crate::spawn_group::anchored::enter_triggers(world);
    });
}

/// port: CargoShip.FixedUpdate — true when the egress left the world.
#[crate::probe::hit]
fn fixed_update_ship(world: &mut World, e: Entity, s: &mut CargoShip) -> bool {
    let kill = update_movement(world, e, s);
    s.lifetime += FIXED_DT;
    kill
}

/// port: CargoShip.UpdateMovement — true when the egress left the world (`Kill`).
#[crate::probe::hit]
fn update_movement(world: &mut World, e: Entity, s: &mut CargoShip) -> bool {
    if !is_ocean_patrol_path_available(world) || !is_valid_target_node(s) {
        return false;
    }
    let (desired, rot_node, kill) = desired_nodes(world, s);
    let throttle = desired_throttle(world, s, desired);
    update_ship(world, e, s, throttle, desired, rot_node);
    write_pose(world, e, s);
    let cameras: Vec<Entity> = crate::children::children_of(world, e).into_iter().filter(|&c| crate::events::is(world, c, "CCTV_RC")).collect();
    super::sub_entities_port::update_camera_network_groups(world, Some(&cameras));
    let reach = if s.approaching { 8.0 } else { 80.0 };
    if distance(s.pos, desired) < reach {
        handle_node_arrival(world, e, s);
    }
    kill
}

/// `transform.forward` / `right`: the managed `rotation * axis`.
/// port: CargoShip.IsOceanPatrolPathAvailable (no `OceanPatrolFar` = empty)
#[crate::probe::hit]
fn is_ocean_patrol_path_available(world: &World) -> bool {
    !world.resource::<CargoData>().patrol.is_empty()
}

/// port: CargoShip.IsValidTargetNode
#[crate::probe::hit]
fn is_valid_target_node(s: &CargoShip) -> bool {
    s.target_node != -1
}

fn forward(s: &CargoShip) -> PVec3 {
    rotate(s.rot, FORWARD)
}

/// port: CargoShip.UpdateShip
#[crate::probe::hit]
fn update_ship(world: &World, e: Entity, s: &mut CargoShip, throttle: f32, desired: PVec3, rot_node: PVec3) {
    let n = flat(normalized_v(desired - s.pos));
    let right = rotate(s.rot, v3(1.0, 0.0, 0.0));
    let num = unity::dot_v(right, n);
    let max_turn = if s.approaching { 6.5 } else { 2.5 };
    let mut target_scale = inverse_lerp_exact(0.05, 0.5, num.abs());
    let back = forward(s);
    if target_scale == 0.0 && unity::dot_v(n, v3(-back.x, -back.y, -back.z)) >= 0.95 {
        target_scale = 1.0;
    }
    let t = (wide(FIXED_DT) * wide(0.2)) as f32;
    s.turn_scale = lerp_exact(s.turn_scale, target_scale, t);
    let sign = if num < 0.0 { -1.0 } else { 1.0 };
    s.turn_speed = (wide(max_turn) * wide(s.turn_scale) * sign) as f32;
    if !s.approaching {
        s.rot = rotate_world(s.rot, UP, (wide(FIXED_DT) * wide(s.turn_speed)) as f32);
    }
    s.throttle = lerp_exact(s.throttle, throttle, t);
    s.velocity = scale(forward(s), (8.0 * wide(s.throttle)) as f32);
    if s.approaching {
        s.velocity = scale(scale(n, s.throttle), 5.0);
        let n2 = flat(normalized_v(rot_node - s.pos));
        if !unity::eq_v(n2, PVec3::ZERO) {
            let q = unity::slerp(s.rot, look_rotation(n2, UP), (wide(FIXED_DT) * wide(0.1)) as f32);
            s.rot = unity::transform::store(q);
        }
    }
    if crate::base::flags::has(world, e, crate::base::flags::RESERVED1) {
        s.velocity = PVec3::ZERO;
    }
    s.pos = s.pos + scale(s.velocity, FIXED_DT);
}

/// port: Transform.Rotate(Vector3 axis, float angle, Space) with `Space.World` → `RotateAroundInternal(axis, angle · Deg2Rad)`.
#[crate::probe::hit]
fn rotate_world(rot: Quat, axis: PVec3, degrees: f32) -> Quat {
    rsf_physics::math::unity::rotate_around_root(rot, axis, (wide(degrees) * wide(0.017453292)) as f32)
}

/// port: CargoShip.CalculateDesiredThrottle
#[crate::probe::hit]
fn desired_throttle(world: &World, s: &mut CargoShip, desired: PVec3) -> f32 {
    let n = normalized_v(desired - s.pos);
    let mut num = inverse_lerp_exact(0.0, 1.0, unity::dot_v(forward(s), n));
    if s.approaching {
        let v = world.resource::<CargoData>().harbors[s.harbor_index as usize].nodes[s.harbor_node as usize].1;
        if v > 0.0 {
            s.last_speed = v;
        }
        num = clamp(num, 0.1, s.last_speed);
    }
    num
}

/// port: CargoShip.CalculateDesiredNodes — `(desiredMoveNode, approachRotationNode, kill)`.
#[crate::probe::hit]
fn desired_nodes(world: &World, s: &CargoShip) -> (PVec3, PVec3, bool) {
    let d = world.resource::<CargoData>();
    if s.approaching {
        let nodes = &d.harbors[s.harbor_index as usize].nodes;
        let at = s.harbor_node as usize;
        let look = if s.look_ahead { (at + 1).min(nodes.len() - 1) } else { at };
        return (nodes[at].0, nodes[look].0, false);
    }
    let mut desired = d.patrol[s.target_node as usize];
    let mut kill = false;
    if s.egressing {
        let out = normalized_v(flat(s.pos));
        let fwd = normalized_v(flat(forward(s)));
        let origin = s.pos + scale(UP, 5.0);
        let ray = |deg: f32| normalized_v(rotate(unity::euler(v3(0.0, deg, 0.0)), fwd));
        let side = [-7.0, 7.0].iter().position(|&deg| hits_avoid(d, origin, ray(deg), 600.0));
        desired = match side {
            Some(0) => s.pos + scale(ray(45.0), 10000.0),
            Some(_) => s.pos + scale(ray(-45.0), 10000.0),
            None => s.pos + scale(out, 10000.0),
        };
        kill = sqr_magnitude(s.pos) > 100_000_000.0 || crate::events::heli::targets::in_deep_sea(s.pos);
    }
    (desired, PVec3::ZERO, kill)
}

/// `GamePhysics.TraceAll(ray, 10, …, max, Trigger layer, Collide)` hitting a FerryAvoid trigger:
/// the sphere sweep meets a FerryAvoid sphere (an initial overlap counts).
fn hits_avoid(d: &CargoData, origin: PVec3, dir: PVec3, max: f32) -> bool {
    let (o, n) = ([wide(origin.x), wide(origin.y), wide(origin.z)], [wide(dir.x), wide(dir.y), wide(dir.z)]);
    d.avoid.iter().any(|a| {
        let c = [wide(a.center.x) - o[0], wide(a.center.y) - o[1], wide(a.center.z) - o[2]];
        let t = (c[0] * n[0] + c[1] * n[1] + c[2] * n[2]).mono_clamp(0.0, wide(max));
        let p = [c[0] - n[0] * t, c[1] - n[1] * t, c[2] - n[2] * t];
        let r = wide(a.radius) + wide(AVOID_RADIUS);
        p[0] * p[0] + p[1] * p[1] + p[2] * p[2] <= r * r
    })
}

/// port: CargoShip.HandleNodeArrival
#[crate::probe::hit]
fn handle_node_arrival(world: &mut World, e: Entity, s: &mut CargoShip) {
    if s.approaching {
        let last = world.resource::<CargoData>().harbors[s.harbor_index as usize].nodes.len() as i32 - 1;
        if s.harbor_node == last {
            harbor::end_harbor_approach(world, e, s);
        } else {
            harbor::advance_harbor_approach(world, e, s);
        }
        return;
    }
    let n = world.resource::<CargoData>().patrol.len() as i32;
    s.target_node = (s.target_node - 1 + n) % n;
    if harbor::finished_docking(world, s) {
        return;
    }
    let hit = world.resource::<CargoData>().harbors.iter().position(|h| h.approach_node as i32 == s.target_node);
    if let Some(i) = hit {
        s.harbor_index = i as i32;
        harbor::start_harbor_approach(world, e, s);
    }
}

/// port: CargoShip.FindInitialNode (the 2 s invoke)
#[crate::probe::hit]
pub fn find_initial_node(world: &mut World, e: Entity) {
    with_ship(world, e, |world, s| s.target_node = closest_node(world, s.pos));
}

/// port: CargoShip.GetClosestNodeToUs — the nearest patrol node whose segment from the ship
/// crosses no FerryAvoid trigger, else the nearest.
#[crate::probe::hit]
pub fn closest_node(world: &World, pos: PVec3) -> i32 {
    let d = world.resource::<CargoData>();
    let (mut any, mut any_sq, mut clear, mut clear_sq) = (-1, f32::INFINITY, -1, f32::INFINITY);
    for (i, &v) in d.patrol.iter().enumerate() {
        let sq = sqr_magnitude(v - pos);
        if sq < any_sq {
            (any, any_sq) = (i as i32, sq);
        }
        if !segment_hits_rig(d, pos, v) && sq < clear_sq {
            (clear, clear_sq) = (i as i32, sq);
        }
    }
    if clear != -1 { clear } else { any.max(0) }
}

/// port: CargoShip.SegmentIntersectsOilRig
#[crate::probe::hit]
fn segment_hits_rig(d: &CargoData, from: PVec3, to: PVec3) -> bool {
    let num = distance(from, to);
    if num <= 0.1 {
        return false;
    }
    hits_avoid(d, from + scale(UP, 5.0), normalized_v(to - from), num + 5.0)
}

/// `Transform.LookAt(target)` on a root: `LookRotation(target − position, up)`.
pub fn look_at(pos: PVec3, target: PVec3) -> Quat {
    unity::transform::store(look_rotation(target - pos, UP))
}
