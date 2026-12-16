//! `DeepSeaManager`'s 1 s `ServerTick` while closed: the `TimeToNextOpening` countdown in its
//! sync vars (weaver ids 0–2: `TimeToWipe` f32, `TimeToNextOpening` f32,
//! `CurrentEntrancePortalDirection` int; `entity::sync_vars`). The save does not carry the
//! invoke's phase: a replay snaps it onto vanilla's `PackedSyncVar` sends (pins `sync_sends`).
//! Opening: `deep_sea_open`; open: `deep_sea_life`; closing: `deep_sea_close`.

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
const TIME_TO_WIPE: u8 = 0;
const TIME_TO_NEXT_OPENING: u8 = 1;
const ENTRANCE: u8 = 2;
/// `DeepSea.wipeCooldownMin` / `wipeCooldownMax` (server vars, default).
pub const WIPE_COOLDOWN: (f32, f32) = (5400.0, 5400.0);

/// The `ServerTick` invoke's next run (sim seconds).
#[derive(Component, Debug, Clone, Copy)]
pub struct DeepSeaTick(f32);

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 12).then(|| vec![0..4, 4..8, 8..12])
}

/// Sync var `id`'s bytes (0 `TimeToWipe`, 1 `TimeToNextOpening`, 2 `CurrentEntrancePortalDirection`).
pub fn var(world: &World, e: Entity, id: u8) -> Option<[u8; 4]> {
    let at = usize::from(id) * 4;
    sync_vars::bytes(world, e)?.get(at..at + 4)?.try_into().ok()
}

fn time_to_next_opening(world: &World, e: Entity) -> Option<f32> {
    var(world, e, TIME_TO_NEXT_OPENING).map(f32::from_le_bytes)
}

/// `CurrentEntrancePortalDirection` (a `CardinalDirection`; 0 = None).
pub fn entrance_direction(world: &World, e: Entity) -> i32 {
    var(world, e, ENTRANCE).map_or(0, i32::from_le_bytes)
}

fn manager_f32(w: &World, e: Entity, id: u8) -> Option<crate::probe::V> {
    ctx::is(w, e, "DeepSeaManager").then(|| crate::probe::V::F32(var(w, e, id).map_or(0.0, f32::from_le_bytes)))
}

fn set_f32(w: &mut World, e: Entity, id: u8, v: &crate::vector::Json) -> Result<(), String> {
    let x = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("not a float: {v}"))?;
    set_var(w, e, id, x.to_le_bytes());
    Ok(())
}

crate::probe::inventory::submit! {
    crate::watch::Field { path: "__sync_TimeToWipe", read: |w, e| manager_f32(w, e, TIME_TO_WIPE), set: Some(|w, e, v| set_f32(w, e, TIME_TO_WIPE, v)) }
}
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "__sync_TimeToNextOpening",
        read: |w, e| manager_f32(w, e, TIME_TO_NEXT_OPENING),
        set: Some(|w, e, v| set_f32(w, e, TIME_TO_NEXT_OPENING, v)),
    }
}
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "__sync_CurrentEntrancePortalDirection",
        read: |w, e| ctx::is(w, e, "DeepSeaManager").then(|| crate::probe::V::Int(entrance_direction(w, e).into())),
        set: Some(|w, e, v| {
            let d = v.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or_else(|| format!("not an int: {v}"))?;
            set_var(w, e, ENTRANCE, d.to_le_bytes());
            Ok(())
        }),
    }
}

/// A sync var's setter: a change queues it.
fn set_var(world: &mut World, e: Entity, id: u8, v: [u8; 4]) {
    let at = usize::from(id) * 4;
    // a fresh manager's record has no syncVars yet: its vars start at their defaults (0)
    if let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(e)
        && let Some(base) = rec.0.base_entity.as_deref_mut()
        && base.sync_vars.is_none()
    {
        base.sync_vars = Some(vec![0; 12]);
    }
    let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 12) else { return };
    if b[at..at + 4] == v {
        return;
    }
    b[at..at + 4].copy_from_slice(&v);
    sync_vars::queue(world, e, id, layout);
}

/// port: DeepSeaManager.set_TimeToNextOpening — a change queues the var.
#[crate::probe::hit]
pub fn set_time_to_next_opening(world: &mut World, e: Entity, v: f32) {
    set_var(world, e, TIME_TO_NEXT_OPENING, v.to_le_bytes());
}

/// port: DeepSeaManager.SetTimeToNextOpening — the property's setter.
#[crate::probe::hit]
pub fn set_next_opening(world: &mut World, e: Entity, v: f32) {
    set_time_to_next_opening(world, e, v);
}

/// port: DeepSeaManager.SetTimeToWipe
#[crate::probe::hit]
pub fn set_time_to_wipe(world: &mut World, e: Entity, v: f32) {
    set_var(world, e, TIME_TO_WIPE, v.to_le_bytes());
}

/// port: DeepSeaManager.set_CurrentEntrancePortalDirection
#[crate::probe::hit]
pub fn set_entrance_direction(world: &mut World, e: Entity, v: i32) {
    set_var(world, e, ENTRANCE, v.to_le_bytes());
}

/// The manager (`PointEntity<DeepSeaManager>.ServerInstance`).
pub fn instance(world: &mut World) -> Option<Entity> {
    with_query::<Entity, With<DeepSeaTick>, _>(world, |q, w| q.iter(w).next())
}

/// Vanilla's runs as its sends place them (sim seconds = its `Time.time`), when pinned.
fn pinned_runs(world: &World, e: Entity) -> Vec<f32> {
    let id = ctx::net_id(world, e);
    let pins = world.get_resource::<SpawnPins>().filter(|_| crate::entity::id_pins::vanilla_rows(world, id));
    let sends = pins.map_or(&[][..], |p| p.notify.sync_sends_of(id));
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
    // the prefab's fields (wipe steps, refs) exist before any open: a loaded open one needs them
    crate::deep_sea_open::data(world);
    let live_save = world.get_resource::<SpawnPins>().is_some_and(|p| p.live_save);
    if !live_save && !ctx::has(world, e, RESERVED2) {
        let (min, max) = WIPE_COOLDOWN;
        let v = crate::rand::range(world, "DeepSeaManager.ResetTimeToNextOpening", min, max.max(min));
        set_next_opening(world, e, v);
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
    instance(world).is_some()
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

pub const SERVER_TICK: &str = "DeepSeaManager.ServerTick";

#[crate::probe::hit]
/// port: DeepSeaManager.OnFlagsChanged — an Open change refreshes the NPC vending map markers.
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if (old ^ new) & OPEN != 0 && ctx::is(world, e, "DeepSeaManager") {
        crate::deployable::display::vending_marker::refresh_deep_sea_map_markers(world);
    }
}

/// port: DeepSeaManager.IsInsideDeepSea(Vector3) — `DeepSeaBounds`, centre (-5900, 0, 0), size 4000.
#[crate::probe::hit]
pub fn is_inside_deep_sea(p: rsf_physics::Vec3) -> bool {
    rsf_physics::terrain::deep_sea::contains(p.x, p.y, p.z)
}

/// port: DeepSeaManager.IsInsideDeepSea(BaseNetworkable) — its world position (a template
/// child's `Transform` is parent-local: the floating cities' planters).
#[crate::probe::hit]
pub fn is_entity_inside_deep_sea(world: &World, entity: Entity) -> bool {
    world.get::<crate::entity::Transform>(entity).is_some() && is_inside_deep_sea(crate::entity::bounds::world_frame(world, entity).0)
}

/// Lockstep runs `ServerTick` from its invoke list (the tap's boot phase): ours' own cadence off.
pub fn hand_tick_to_lockstep(world: &mut World) {
    if let Some(e) = instance(world) {
        world.entity_mut(e).insert(DeepSeaTick(f32::INFINITY));
    }
}

/// port: DeepSeaManager.ServerTick — the closed branch, then the open one
/// ([`crate::deep_sea_life::open_tick`]).
#[crate::probe::hit]
pub fn server_tick(world: &mut World, e: Entity) {
    if !ctx::has(world, e, OPEN) && !ctx::has(world, e, BUSY) {
        let Some(v) = time_to_next_opening(world, e) else { return };
        if v <= 0.0 {
            crate::deep_sea_open::open(world, e);
        } else {
            set_time_to_next_opening(world, e, v - 1.0);
        }
    }
    crate::deep_sea_life::open_tick(world, e);
}
