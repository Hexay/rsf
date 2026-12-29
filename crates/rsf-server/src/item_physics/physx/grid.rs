//! Each launch's first step on vanilla's fixed-step grid (replays with BodyTap `launch` records).
//! Vanilla first steps a body at the `FixedUpdate` after the frame that spawned it: step
//! `floor(Time.time / FIXED_DT) + 1`. Ours handles the RPC within a step of that frame, so bodies
//! launched while another moves can start a step further apart than vanilla's, and meet a step
//! off. `Grid` keeps vanilla's step index minus ours, set when nothing moves with one step of
//! slack, and each launch waits for its step (`JoinAt`).

use bevy_ecs::prelude::*;

use crate::gather::pins::SpawnPins;
use crate::item_physics::FIXED_DT;

/// Ours' step index = vanilla's − this.
#[derive(Resource, Debug, Default)]
pub struct Grid(Option<i64>);

/// Our step at which a pending body joins.
#[derive(Component, Debug, Clone, Copy)]
pub struct JoinAt(i64);

/// Ours' launches may run up to this many steps behind vanilla's frame.
const SLACK: i64 = 1;

/// Our step index for the step ending at physics time `now`.
pub fn index(now: f32) -> i64 {
    // as-ok: our step index; physics time is finite and small
    (now / FIXED_DT).round() as i64
}

/// Vanilla's first step for `e`'s launch.
fn vanilla_step(world: &World, e: Entity) -> Option<i64> {
    let uid = super::reference::vanilla_uid(world, e)?;
    let tt = world.get_resource::<SpawnPins>()?.clocks.launch.get(&uid.to_string())?.front()?.tt?;
    // as-ok: our step index from a recorded vanilla time
    Some((f32::from_bits(tt) / FIXED_DT).floor() as i64 + 1)
}

/// Whether pending `e` joins at our step `ours`; `moving`: some body is awake or waiting.
pub fn due(world: &mut World, e: Entity, ours: i64, moving: bool) -> bool {
    if let Some(&JoinAt(at)) = world.get::<JoinAt>(e) {
        return ours >= at;
    }
    let Some(k) = vanilla_step(world, e) else { return true };
    let mut grid = world.get_resource_or_init::<Grid>();
    let offset = match grid.0 {
        Some(o) if moving => o,
        _ => k - ours - SLACK,
    };
    grid.0 = Some(offset);
    let at = k - offset;
    if at < ours {
        tracing::debug!(target: "physx_trace", "launch {e:?} joins {} step(s) after vanilla's", ours - at);
    }
    world.entity_mut(e).insert(JoinAt(at));
    ours >= at
}

/// Pending `e`, made by a command, joins at the first step after that command's frame.
/// TODO(exact): every other body a command makes (vendor boats, thrown and dropped items without a `launch` record).
pub fn join_after_commands(world: &mut World, e: Entity) {
    let at = index(crate::clocks::fixed::first_step_after_commands(world));
    world.entity_mut(e).insert(JoinAt(at));
}

/// Whether a launch is waiting for its step.
pub fn waiting(world: &mut World) -> bool {
    world.query_filtered::<(), With<JoinAt>>().iter(world).next().is_some()
}

pub fn joined(world: &mut World, e: Entity) {
    world.entity_mut(e).remove::<JoinAt>();
}
