//! `DeepSeaManager`'s 1 s `ServerTick` while closed: the `TimeToNextOpening` countdown in its
//! sync vars (weaver ids 0–2: `TimeToWipe` f32, `TimeToNextOpening` f32,
//! `CurrentEntrancePortalDirection` int; `entity::sync_vars`). The save does not carry the
//! invoke's phase: a replay snaps it onto vanilla's `PackedSyncVar` sends (pins `sync_sends`).
//! Not ported: `OpenDeepSea`/`CloseDeepSea` and the open state (wipe countdown, steps, radiation).

use std::ops::Range;

use bevy_ecs::prelude::*;

use crate::base::flags::{BUSY, OPEN, RESERVED2};
use crate::deployable::ctx;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::entity::sync_vars::{self, SEND_DELAY};
use crate::gather::pins::SpawnPins;
use crate::populate::pinned::SEND_LAG;

const PERIOD: f32 = 1.0;
/// `InvokeRepeating(ServerTick, 5f, 1f)`'s first delay.
const FIRST: f32 = 5.0;
const TIME_TO_NEXT_OPENING: u8 = 1;
/// `DeepSea.wipeCooldownMin` / `wipeCooldownMax` (server vars, default).
pub const WIPE_COOLDOWN: (f32, f32) = (5400.0, 5400.0);

/// The `ServerTick` invoke's next run (sim seconds).
#[derive(Component, Debug, Clone, Copy)]
pub struct DeepSeaTick(f32);

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 12).then(|| vec![0..4, 4..8, 8..12])
}

fn time_to_next_opening(world: &World, e: Entity) -> Option<f32> {
    let b = sync_vars::bytes(world, e)?;
    Some(f32::from_le_bytes(b.get(4..8)?.try_into().ok()?))
}

/// port: DeepSeaManager.SetTimeToNextOpening (the sync var's setter: a change queues it).
#[crate::probe::hit]
fn set_time_to_next_opening(world: &mut World, e: Entity, v: f32) {
    let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 12) else { return };
    if b[4..8] == v.to_le_bytes() {
        return;
    }
    b[4..8].copy_from_slice(&v.to_le_bytes());
    sync_vars::queue(world, e, TIME_TO_NEXT_OPENING, layout);
}

/// Vanilla's runs as its sends place them (sim seconds = its `Time.time`), when pinned.
fn pinned_runs(world: &World, e: Entity) -> Vec<f32> {
    let id = ctx::net_id(world, e);
    let sends = world.get_resource::<SpawnPins>().map_or(&[][..], |p| p.notify.sync_sends_of(id));
    sends.iter().map(|&t| t as f32 - SEND_DELAY - SEND_LAG).collect()
}

/// port: DeepSeaManager.StartServerTick (ServerInit, or PostServerLoad of a loaded one). A
/// replayed window's save was live: vanilla neither re-rolled the countdown nor restarted the
/// invoke there, so its first run is on the grid of vanilla's first send.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "DeepSeaManager") {
        return;
    }
    let live_save = world.get_resource::<SpawnPins>().is_some_and(|p| p.live_save);
    if !live_save && !ctx::has(world, e, RESERVED2) {
        let (min, max) = WIPE_COOLDOWN;
        let v = crate::rand::range(world, "DeepSeaManager.ResetTimeToNextOpening", min, max.max(min));
        set_time_to_next_opening(world, e, v);
    }
    let now = ctx::now(world);
    let next = match pinned_runs(world, e).first() {
        Some(&first) => {
            let at = first - ((first - now) / PERIOD).floor() * PERIOD;
            if at <= now { at + PERIOD } else { at }
        }
        None if live_save => now + PERIOD,
        None => now + FIRST,
    };
    world.entity_mut(e).insert(DeepSeaTick(next));
}

/// The recorded run within half a period of `next`, else `next`.
fn snap(world: &World, e: Entity, next: f32) -> f32 {
    let runs = pinned_runs(world, e);
    runs.into_iter().filter(|r| (r - next).abs() <= PERIOD / 2.0).min_by(|a, b| (a - next).abs().total_cmp(&(b - next).abs())).unwrap_or(next)
}

/// `PointEntity<DeepSeaManager>.ServerInstance != null`.
pub fn server_instance(world: &mut World) -> bool {
    with_query::<(), With<DeepSeaTick>, _>(world, |q, w| q.iter(w).next().is_some())
}

/// The due `ServerTick` runs (every frame: Inbound).
pub fn frame(world: &mut World) {
    let now = ctx::now(world);
    let due: Vec<(u64, Entity, f32)> = with_query::<(Entity, &Networkable, &DeepSeaTick), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, _, t)| t.0 <= now).map(|(e, n, t)| (n.id.0, e, t.0)).collect()
    });
    for (_, e, at) in due {
        server_tick(world, e);
        // InvokeHandlerBase.DoTick: the next run stays on the invoke's grid.
        let next = snap(world, e, now + PERIOD - (now - at) % PERIOD);
        world.entity_mut(e).insert(DeepSeaTick(next));
    }
}

/// port: DeepSeaManager.ServerTick — the closed branch.
#[crate::probe::hit]
fn server_tick(world: &mut World, e: Entity) {
    if ctx::has(world, e, OPEN) || ctx::has(world, e, BUSY) {
        // TODO: the open state's TimeToWipe countdown, wipe steps and radiation volume.
        return;
    }
    let Some(v) = time_to_next_opening(world, e) else { return };
    if v <= 0.0 {
        // TODO: OpenDeepSea.
        return;
    }
    set_time_to_next_opening(world, e, v - 1.0);
}
