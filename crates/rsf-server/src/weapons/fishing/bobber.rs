//! `FishingBobber`: its flight from the rod to the water, and where the fish and the player drag it.
//! TODO(exact): its Rigidbody and `Buoyancy.Cycle` after the flight (vanilla bobs: an `EntityPosition` each 0.1 s tick);
//! ours rests at the target. `item_physics::physx::buoyancy_cycle` has the cycle, for boats only (`boat::held`).
//! TODO(exact): `BuoyancyPoint.Start`'s `Random.Range(0, 20)` at the bobber's first frame.

use bevy_ecs::prelude::*;
use rsf_ai::math::remap_clamped;
use rsf_physics::Vec3;

use super::catch::SIGHT_MASK;
use super::fight::Pull;
use super::fight::fish_state::{PULLING_BACK, PULLING_LEFT, PULLING_RIGHT};
use super::{UP, fishing_mut};
use crate::deployable::ctx::now;
use crate::entity::bounds::{position, rotation_of};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::kill::BOBBER_TIME_OUT;
use crate::entity::invoke_lockstep::{cancel, invoke, invoke_repeating, rearm};
use crate::entity::{NetIndex, Networkable, player_eyes};
use crate::item_physics::{net_position, pose_write};
use crate::math::mathf::{clamp, ping_pong};
use crate::math::unity::builtins::{neg_v, right};
use crate::math::unity::structs::ray;
use crate::math::unity::{
    FORWARD, add_v, angle_v, lerp_v, look_rotation, magnitude, normalized_v, rotate, scale_v, sub_v, transform,
};
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::truth::fishable::Fishable;

const PREFAB: &str = "assets/prefabs/tools/fishing rod/bobber/bobber.entity.prefab";
const FLIGHT: f32 = 0.8;
const MAX_DURATION: f32 = 150.0;
/// bobber.entity's fields.
const HORIZONTAL_MOVE_SPEED: f32 = 1.2;
const PULL_AWAY_MOVE_SPEED: f32 = 1.3;
const SIDEWAYS_INPUT_FORCE: f32 = 0.8;
const REEL_IN_MOVE_SPEED: f32 = 0.6;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Cast {
    from: Vec3,
    to: Vec3,
    /// `initialCastTime`
    at: f32,
    /// `initialDirection`
    direction: Vec3,
    /// `TireAmount`
    tire: f32,
}

fn wide(v: f32) -> f64 {
    f64::from(v)
}

fn flat(v: Vec3) -> Vec3 {
    Vec3 { y: 0.0, ..v }
}

/// `CreateEntity`, `transform.forward`, `Spawn` and `InitialiseBobber`.
pub fn spawn(world: &mut World, player: Entity, from: Vec3, forward: Vec3, to: Vec3) -> Option<Entity> {
    let Some(prefab) = world.resource::<Prefabs>().id_of(PREFAB) else {
        tracing::error!("fishing: no prefab {PREFAB}");
        return None;
    };
    let at = crate::math::Vec3::new(from.x, from.y, from.z);
    let e = crate::entity::spawn::create_entity_rotated(world, prefab, at, look_rotation(forward, UP))?;
    net_position::start_synced(world, e);
    initialise(world, e, player, from, to);
    Some(e)
}

/// port: FishingBobber.InitialiseBobber
#[crate::probe::hit]
fn initialise(world: &mut World, e: Entity, player: Entity, from: Vec3, to: Vec3) {
    let cast = Cast { from, to, at: now(world), direction: flat(player_eyes::head_forward(world, player)), tire: 0.0 };
    // a bobber that timed out was killed without `kill` below
    let mut casts = std::mem::take(&mut fishing_mut(world).casts);
    casts.retain(|&e, _| world.get::<Networkable>(e).is_some());
    casts.insert(e, cast);
    fishing_mut(world).casts = casts;
    invoke_repeating(world, e, Invoke::ProcessInitialCast, 0.0, 0.0);
    invoke(world, e, Invoke::Kill(BOBBER_TIME_OUT), MAX_DURATION);
}

/// port: FishingBobber.ProcessInitialCast
#[crate::probe::hit]
pub fn process_initial_cast(world: &mut World, e: Entity) {
    let Some(c) = cast_of(world, e) else { return };
    let since = now(world) - c.at;
    if since > FLIGHT {
        place(world, e, c.to);
        cancel(world, e, Invoke::ProcessInitialCast);
        return;
    }
    rearm(world, e, Invoke::ProcessInitialCast, 0.0);
    let t = since / FLIGHT;
    let top = add_v(lerp_v(c.from, c.to, 0.5), scale_v(UP, 1.5));
    place(world, e, lerp_v(lerp_v(c.from, top, t), lerp_v(top, c.to, t), t));
}

fn cast_of(world: &World, e: Entity) -> Option<Cast> {
    world.resource::<NetIndex>().1.fishing.casts.get(&e).copied()
}

/// `TireAmount`
pub fn tire(world: &World, e: Entity) -> f32 {
    cast_of(world, e).map_or(0.0, |c| c.tire)
}

/// `Time.deltaTime`
pub fn delta(world: &World) -> f32 {
    crate::determinism::start::delta(world).min(SimTime::MAX_DELTA)
}

/// port: FishingBobber.ServerMovementUpdate — the fish's state after it (flipped where it can't go on).
#[crate::probe::hit]
pub fn movement_update(world: &mut World, e: Entity, pull: Pull, state: i32, player: Vec3, fish: &Fishable, strength: f32) -> i32 {
    let Some(at) = position(world, e) else { return state };
    let to_player = normalized_v(sub_v(player, at));
    let dt = wide(delta(world));
    let force = wide(clamp(ping_pong(now(world), 2.0), 0.2, 2.0));
    let q = rotation_of(world, e);
    let (right, forward) = (rotate(q, right()), rotate(q, FORWARD));
    let swim = |speed: f32, held: bool| (dt * wide(speed) * force * wide(fish.move_multiplier) * if held { 0.5 } else { 1.0 }) as f32;
    let has = |s: i32| state & s == s;

    let mut step = Vec3::ZERO;
    if has(PULLING_LEFT) {
        step = scale_v(right, swim(HORIZONTAL_MOVE_SPEED, pull.right));
    }
    if has(PULLING_RIGHT) {
        step = scale_v(neg_v(right), swim(HORIZONTAL_MOVE_SPEED, pull.left));
    }
    if has(PULLING_BACK) {
        step = add_v(step, scale_v(neg_v(forward), swim(PULL_AWAY_MOVE_SPEED, pull.back)));
    }
    let tire = tired(tire(world, e), pull, state, dt);
    if let Some(c) = fishing_mut(world).casts.get_mut(&e) {
        c.tire = tire;
    }
    let sideways = (dt * wide(SIDEWAYS_INPUT_FORCE) * wide(strength)) as f32;
    if pull.left && !has(PULLING_LEFT) {
        step = add_v(step, scale_v(right, sideways));
    } else if pull.right && !has(PULLING_RIGHT) {
        step = add_v(step, scale_v(neg_v(right), sideways));
    }
    if pull.back {
        let easier = remap_clamped(tire, 0.0, 5.0, 1.0, 3.0);
        let reel = wide(REEL_IN_MOVE_SPEED) * wide(fish.reel_in_speed_multiplier) * wide(easier) * dt * wide(strength);
        step = add_v(step, scale_v(to_player, reel as f32));
    }
    let facing = transform::store(look_rotation(sub_v(Vec3 { y: at.y, ..player }, at), UP));
    let next = add_v(at, step);
    if is_direction_valid(world, e, at, next, magnitude(step), player) {
        pose_write::write(world, e, next, facing);
        state
    } else {
        pose_write::write(world, e, at, facing);
        flip_horizontal(state)
    }
}

/// The new `TireAmount`: a sideways pull tires the fish, more so straight against it.
fn tired(tire: f32, pull: Pull, state: i32, dt: f64) -> f32 {
    if !(pull.left || pull.right) {
        return (wide(tire) - dt * wide(0.1)) as f32;
    }
    let against = pull.left && state == PULLING_RIGHT || pull.right && state == PULLING_LEFT;
    (wide(tire) + dt * wide(if against { 1.25 } else { 0.8 })) as f32
}

/// port: FishingBobber.IsDirectionValid
#[crate::probe::hit]
fn is_direction_valid(world: &World, e: Entity, at: Vec3, next: Vec3, length: f32, player: Vec3) -> bool {
    let Some(c) = cast_of(world, e) else { return false };
    if angle_v(flat(normalized_v(sub_v(next, player))), c.direction) > 60.0 {
        return false;
    }
    let way = ray(at, normalized_v(sub_v(next, at)));
    crate::physics::game_port::trace_realm(world, way.origin, way.direction, 0.1, length, SIGHT_MASK, None).is_none()
}

/// port: FishStateExtensions.FlipHorizontal
#[crate::probe::hit]
fn flip_horizontal(state: i32) -> i32 {
    if state & PULLING_LEFT != 0 {
        (state | PULLING_RIGHT) & !PULLING_LEFT
    } else if state & PULLING_RIGHT != 0 {
        (state | PULLING_LEFT) & !PULLING_RIGHT
    } else {
        state
    }
}

fn place(world: &mut World, e: Entity, p: Vec3) {
    let q = rotation_of(world, e);
    pose_write::write(world, e, p, q);
}

pub fn kill(world: &mut World, e: Entity) {
    fishing_mut(world).casts.remove(&e);
    crate::entity::kill::kill(world, e);
}
