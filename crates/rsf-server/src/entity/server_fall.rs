//! `BasePlayer.SetServerFall` / `ServerFall`: a sleeping or incapacitated player drops to the
//! ground. Ours runs the first invoke only (the landing); a player still in the air after it
//! stops where it is (TODO: the 0.1 s re-invokes, fall damage, water/inside-terrain stops).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use super::network::{send_network_update_position, subscribers_in_order, try_schedule_group_update};
use super::player::{Player, flags, life};
use super::{NetworkDirty, Transform};
use crate::physics::Physics;

const FALL_TICK_RATE: f32 = 0.1;
const MASK: i32 = 1_537_286_401;
const RADIUS: f32 = 0.5;
const HALF_DUCKED: f32 = 1.1 * 0.5;

/// Per falling player: (`lastFallTime`, `fallVelocity`) as `SetServerFall(true)` set them.
#[derive(Resource, Default)]
struct FallClocks(HashMap<Entity, (f32, f32)>);

/// port: BasePlayer.SetServerFall (wantsOn, not yet invoking): records `lastFallTime =
/// Time.time - fallTickRate` and `fallVelocity = estimatedVelocity.y`. Call before setting the flag.
#[crate::probe::hit]
pub fn arm_clock(world: &mut World, e: Entity) {
    if world.get::<Player>(e).is_none_or(|p| p.has(flags::SERVER_FALL)) {
        return;
    }
    let now = crate::clocks::frames::vanilla_now(world)
        .map_or_else(|| world.resource::<crate::sim::SimTime>().seconds(), |t| t as f32);
    let vy = super::estimated::get(world, e).velocity.y;
    world.get_resource_or_init::<FallClocks>().0.insert(e, (now, vy));
}

/// port: BasePlayer.ServerFall — its first run, in the frame after `SetServerFall(true)`: a dead,
/// parented, or awake and not incapacitated player stops falling; else it lands where the
/// sphere (then ray) cast down hits, `MovePosition` there, whose `TransformChanged` sends one
/// EntityPosition and starts the 5 s group invoke (`TryScheduleUpdateNetworkGroup`).
#[crate::probe::hit]
pub fn server_fall(world: &mut World) {
    for e in subscribers_in_order(world) {
        run(world, e);
    }
}

/// One player's [`server_fall`] run, when its ServerFall flag is on.
pub fn run(world: &mut World, e: Entity) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let Some(mut p) = world.get_mut::<Player>(e).filter(|p| p.has(flags::SERVER_FALL)) else {
        return;
    };
    p.set(flags::SERVER_FALL, false);
    let incapacitated = p.has(crate::combat::wounded::INCAPACITATED);
    let falls = p.lifestate == life::ALIVE && p.parent.is_none() && (incapacitated || p.has(flags::SLEEPING));
    world.entity_mut(e).insert(NetworkDirty);
    let clock = world.get_resource_mut::<FallClocks>().and_then(|mut c| c.0.remove(&e));
    if !falls {
        return;
    }
    let pos: PVec3 = world.get::<Transform>(e).map(|t| t.position.into()).unwrap_or_default();
    let (armed, vy) = clock.unwrap_or((now, 0.0));
    // Gotcha: InvokeRandomized(delay 0) runs in SetServerFall's own frame: Time.time is unchanged.
    let dt = armed - (armed - FALL_TICK_RATE);
    let fall_velocity = vy + -9.81 * 2.5 * 0.5 * dt;
    let fall = (fall_velocity * dt).abs();
    match land(world, pos, fall) {
        Some(to) => {
            super::estimated::update(world, e, to, to, dt);
            if to != pos {
                move_to(world, e, to);
            }
        }
        None => super::estimated::update(world, e, pos, pos + v3(0.0, -1.0, 0.0) * fall, dt),
    }
    send_network_update_position(world, e);
    try_schedule_group_update(&mut world.entity_mut(e), now);
}

/// ServerFall's landing point for a drop of `fall` this tick, `None` when nothing is below.
fn land(world: &World, pos: PVec3, fall: f32) -> Option<PVec3> {
    let phys = world.get_resource::<Physics>()?;
    let game = phys.game();
    let origin = pos + v3(0.0, RADIUS + HALF_DUCKED, 0.0);
    let down = v3(0.0, -1.0, 0.0);
    let mask = game.handle_ignore_collision(origin, MASK);
    let mask = game.handle_ignore_collision(origin + down * (fall + HALF_DUCKED), mask);
    let filter = QueryFilter::mask(mask);
    let lower = |by: f32| pos + down * by;
    if let Some(h) = phys.world.spherecast(origin, down, RADIUS, fall + HALF_DUCKED, &filter) {
        return Some(if h.distance > HALF_DUCKED { lower(h.distance - HALF_DUCKED) } else { pos });
    }
    let h = phys.world.raycast(origin, down, fall + RADIUS + HALF_DUCKED, &filter)?;
    Some(if h.distance > HALF_DUCKED - RADIUS { lower(h.distance - HALF_DUCKED - RADIUS) } else { pos })
}

/// `MovePosition` of a sleeper: the transform, its colliders and tick history.
fn move_to(world: &mut World, e: Entity, to: PVec3) {
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = to.into();
    }
    super::tick_history::record(world, e);
    super::colliders::move_colliders(world, e);
}
