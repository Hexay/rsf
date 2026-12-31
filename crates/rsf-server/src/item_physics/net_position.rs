//! A physics body's `NetworkPositionTick`: `syncPosition` makes `ServerInit` start
//! `InvokeRandomized(NetworkPositionTick, rate, rate × 0.95, rate × 0.05)` (`PositionTickRate`:
//! 0.1, a `PlayerCorpse`'s 0.05); each run while the transform changed (and six more after it
//! stops) is a `TransformChanged` → `EntityPosition` stamped with `GetNetworkTime` (a
//! `DroppedItem`'s `Time.fixedTime`, else `Time.time`), plus the 5 s group update. The 2026-10-27
//! M5 capture shows that cadence (docs/server/METABOLISM.md § Dropped items).

use bevy_ecs::prelude::*;

use super::PhysicsClock;
use crate::entity::invoke_handler::{InvokeHandler, cancel_invoke, invoke_randomized};
use crate::entity::network::{send_position_at, try_schedule_group_update};
use crate::clocks::pins::InvokeAt;
use crate::sim::SimTime;

/// `BaseEntity.PositionTickRate`.
pub const RATE: f32 = 0.1;

/// The invoke's state; `changed` stands for `transform.hasChanged` (a fixed step of an awake body
/// writes its pose back).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct PositionTick {
    pub next: f32,
    pub stopped: u8,
    pub changed: bool,
    /// `PositionTickRate`.
    pub rate: f32,
    /// `GetNetworkTime` is `Time.fixedTime` (a `DroppedItem`'s), not `Time.time`.
    pub fixed_time: bool,
    /// `TransformChanged` schedules `UpdateNetworkGroup` (5 s after a move).
    pub group: bool,
}

/// port: BaseEntity.ToggleNetworkPositionTick — a `DroppedItem`'s, from `ServerInit`.
#[crate::probe::hit]
pub fn start(world: &mut World, e: Entity) {
    start_with(world, e, RATE, true);
}

/// `ToggleNetworkPositionTick` at `rate`; the ±5 % `Random.Range` per run is left out (its mean;
/// no draw on the shared stream).
/// A pinned body vanilla had at rest starts past the stop tail ([`super::rest_pins`]).
/// TODO(exact): no botfarm window has a subscriber at its start, so every pinned body starts
/// changed; missing input: each body's `ticksSinceStopped` at the start mark. The tick phase is
/// unpinned too (net-handover § TransformChanged's NetCache).
pub fn start_with(world: &mut World, e: Entity, rate: f32, fixed_time: bool) {
    let now = world.resource::<SimTime>().seconds();
    let rest = super::rest_pins::at_rest(world, e);
    let stopped = if rest { crate::entity::position_tick::TICKS_AFTER_STOP } else { 0 };
    world.entity_mut(e).insert(PositionTick { next: now + rate, stopped, changed: !rest, rate, fixed_time, group: true });
}

/// port: BaseEntity.ServerInit's `ToggleNetworkPositionTick` for a `syncPosition` prefab (gibs,
/// fireballs: `TransformChanged` kills one that left `ValidBounds`); the ±5 % jitter at its mean.
#[crate::probe::hit]
pub fn start_synced(world: &mut World, e: Entity) {
    let prefab = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.prefab_id);
    if let Some((rate, fixed)) = world.resource::<crate::truth::Prefabs>().get(prefab).and_then(|p| p.position_tick).filter(|t| t.0 >= 0.0) {
        start_with(world, e, rate, fixed);
    }
}

/// [`start_synced`] with the `Random.Range` jitter and on vanilla's clock ([`run_late`]).
pub fn start_synced_late(world: &mut World, e: Entity) {
    start_synced(world, e);
    late(world, e);
}

/// `ToggleNetworkPositionTick(true)` of an entity whose prefab has `syncPosition` off, on [`run_late`]'s clock.
pub fn toggle_on(world: &mut World, e: Entity) {
    start_with(world, e, toggled_rate(world, e), false);
    late(world, e);
}

/// `PositionTickRate` of an entity [`toggle`]d: `BaseMountable`'s override (a vine), else [`RATE`].
fn toggled_rate(world: &World, e: Entity) -> f32 {
    if crate::deployable::ctx::is(world, e, "BaseMountable") { 0.05 } else { RATE }
}

/// port: BaseEntity.ToggleNetworkPositionTick of an entity whose prefab has `syncPosition` off: [`toggle_on`]'s state and
/// the invoke; nothing when it already is as asked.
/// TODO(exact): `ticksSinceStopped` starts over when it is turned on again
#[crate::probe::hit]
pub fn toggle(world: &mut World, e: Entity, on: bool) {
    if world.get::<PositionTick>(e).is_some() == on {
        return;
    }
    let (method, initial, repeat, random) = crate::determinism::start_list::position_tick(toggled_rate(world, e));
    if on {
        toggle_on(world, e);
        invoke_randomized(world, e, method, initial, repeat, random);
    } else {
        world.entity_mut(e).remove::<(PositionTick, LateTick)>();
        cancel_invoke(world, e, method);
    }
}

fn late(world: &mut World, e: Entity) {
    let now = crate::clocks::vanilla::time(world) as f32;
    let Some(mut t) = world.get_mut::<PositionTick>(e) else { return };
    t.next = now + t.rate;
    world.entity_mut(e).insert(LateTick);
}

/// `BaseEntity.ServerInit`'s `ToggleNetworkPositionTick` state for an animal given a brain: it
/// starts past the stop tail (`changed` comes from its first move, [`mark_changed`]). The caller
/// inserts it with the brain (gotcha: a later insert makes new archetypes, reordering the brains'
/// table walk).
/// Its first due, stop count and `hasChanged` are the window save's (JitterTap `invoke_at`: `at`, or
/// `initial` after the save), else one `rate` from now (vanilla's clock, [`run_late`]): past the tail on a
/// free clock; under lockstep as Unity's fresh transform (`hasChanged` set, no stops), since vanilla's
/// boot runs no `NetworkPositionTick` before the start frame (det-invokereg: each loaded animal's
/// first run schedules `UpdateNetworkGroup`), and an in-window spawn is fresh.
/// TODO(exact): a free clock's in-window spawned animal sends its tail too (no invoke_at for it); a
/// saved animal's `UpdateNetworkGroup` invoke pending at the save is unrecorded (none assumed).
pub fn animal_tick(world: &World, e: Entity) -> Option<PositionTick> {
    let net = world.get::<crate::entity::Networkable>(e)?;
    let (rate, fixed_time) = world.resource::<crate::truth::Prefabs>().get(net.prefab_id)?.position_tick.filter(|t| t.0 >= 0.0)?;
    let now = crate::clocks::vanilla::time(world) as f32;
    let key = format!("default/{}/{}", net.id.0, crate::determinism::start_list::position_tick(rate).0);
    let pin = world.get_resource::<crate::gather::pins::SpawnPins>().and_then(|p| p.clocks.invoke_at.get(&key).copied());
    let next = match pin {
        Some(InvokeAt { at: Some(at), .. }) => f32::from_bits(at),
        Some(InvokeAt { initial: Some(i), .. }) => now + f32::from_bits(i),
        _ => now + rate,
    };
    let fresh = crate::determinism::lockstep_on(world);
    let stopped = pin.and_then(|p| p.stopped).unwrap_or(if fresh { 0 } else { crate::entity::position_tick::TICKS_AFTER_STOP });
    let changed = pin.and_then(|p| p.changed).unwrap_or(fresh);
    Some(PositionTick { next, stopped, changed, rate, fixed_time, group: true })
}

/// [`animal_tick`] of a loaded NPC without a brain (a shopkeeper).
pub fn start_loaded(world: &mut World, e: Entity) {
    if let Some(t) = animal_tick(world, e) {
        world.entity_mut(e).insert((t, LateTick));
    }
}

/// `transform.hasChanged = true` on a ticker; false when `e` has no tick.
pub fn mark_changed(world: &mut World, e: Entity) -> bool {
    let Some(mut t) = world.get_mut::<PositionTick>(e) else { return false };
    t.changed = true;
    true
}

/// `root` moved: Unity sets `hasChanged` on every transform under it too, though a child's own
/// pose stays put (its `EntityPosition`s repeat the same local pose).
/// TODO(exact): a saved child (`Restored`'s parent, no `Parented`) has no tick, so it sends none.
pub fn mark_carried(world: &mut World, root: Entity) {
    let tickers: Vec<Entity> = crate::entity::net_cached::with_query::<Entity, With<PositionTick>, _>(world, |q, w| q.iter(w).collect());
    for e in tickers {
        if e != root && crate::children::has_entity_in_parents(world, e, root) {
            mark_changed(world, e);
        }
    }
}

/// A brain-driven animal's tick, or a bobber's: it runs in `InvokeHandler.LateUpdate`'s slot ([`run_late`]),
/// after Update moved the agent, so it sends this frame's pose.
#[derive(Component, Debug, Clone, Copy)]
pub struct LateTick;

/// Runs the ticks due this frame that no handler holds, in `InvokeHandler.LateUpdate`'s slot.
pub fn run(world: &mut World) {
    run_due::<Without<LateTick>>(world);
}

/// The [`LateTick`]s due this frame (`schedule::invokes::run_late_invokes`), on vanilla's clock as
/// the brains are: `InvokeHandlerBase.DoTick`'s repeat, `Random.Range(-random, random)` pinned per
/// entity (`rand::jitter`; unrecorded: its mean, 0).
pub fn run_late(world: &mut World) {
    let now = crate::clocks::vanilla::time(world) as f32;
    let mut due: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable, &PositionTick), With<LateTick>, _>(world, |q, world| {
        q.iter(world).filter(|(e, _, t)| t.next <= now && !on_handler(world, *e)).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    due.sort_by_key(|&(id, _)| id);
    for (id, e) in due {
        let Some(rate) = world.get::<PositionTick>(e).map(|t| t.rate) else { continue };
        let (method, _, repeat, random) = crate::determinism::start_list::position_tick(rate);
        let jitter = crate::rand::jitter::pinned(world, method, id, random).unwrap_or(0.0);
        let Some(mut t) = world.get_mut::<PositionTick>(e) else { continue };
        t.next = now + repeat - (now - t.next) % repeat + jitter;
        let (fixed, group) = (t.fixed_time, t.group);
        if tick(&mut t) {
            transform_changed(world, e, fixed, group);
        }
    }
}

fn run_due<F: bevy_ecs::query::QueryFilter + 'static>(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable, &PositionTick), F, _>(world, |q, world| {
        q.iter(world).filter(|(e, _, t)| t.next <= now && !on_handler(world, *e)).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    due.sort_by_key(|&(id, _)| id);
    for (_, e) in due {
        let Some(mut t) = world.get_mut::<PositionTick>(e) else { continue };
        let repeat = t.rate - t.rate * 0.05;
        t.next = now + repeat - (now - t.next) % repeat;
        let (fixed, group) = (t.fixed_time, t.group);
        if tick(&mut t) {
            transform_changed(world, e, fixed, group);
        }
    }
}

/// Lockstep's handler drives bodies' ticks. TODO: a free-clock world's handler too (vanilla's),
/// judged on its own live A/B (research/invorder-handover.md § Open).
fn handler_runs(world: &World) -> bool {
    crate::determinism::lockstep_on(world) && world.contains_resource::<InvokeHandler>()
}

/// One of lockstep's handlers, frame or fixed time, runs `e`'s `NetworkPositionTick` invoke ([`handler_tick`]), not this clock.
fn on_handler(world: &World, e: Entity) -> bool {
    handler_runs(world) && (world.resource::<InvokeHandler>().is_invoking(e, crate::npc::poses::NPT) || crate::entity::invoke_fixed::ticks(world, e))
}

/// The handler's `NetworkPositionTick` run for a body's or [`LateTick`] animal's [`PositionTick`]
/// under lockstep, in its list slot (the `UpdateNetworkGroup` adds keep vanilla's order); false otherwise.
pub fn handler_tick(world: &mut World, e: Entity) -> bool {
    if !handler_runs(world) || world.get::<PositionTick>(e).is_none() {
        return false;
    }
    tick_now(world, e);
    true
}

/// One `NetworkPositionTick` of `e` now (the handler's or the vector invoker's), its schedule untouched.
pub fn tick_now(world: &mut World, e: Entity) {
    let Some(mut t) = world.get_mut::<PositionTick>(e) else { return };
    let (fixed, group) = (t.fixed_time, t.group);
    if tick(&mut t) {
        transform_changed(world, e, fixed, group);
    }
}

/// port: BaseEntity.NetworkPositionTick — whether `TransformChanged` runs.
#[crate::probe::hit(vector = skip("one invoker per tag: entity::position_tick_vector"))]
pub fn tick(t: &mut PositionTick) -> bool {
    if !crate::entity::position_tick::step(&mut t.stopped, t.changed) {
        return false;
    }
    t.changed = false;
    true
}

/// port: BaseEntity.TransformChanged — `InvalidateNetworkCache`, `TryScheduleUpdateNetworkGroup`, then
/// (`ShouldUpdateNetworkPosition`: `syncPosition`, and a `DroppedItem`'s rigidbody is never
/// kinematic here) the position; outside `ValidBounds`, `OnInvalidPosition` kills it instead.
#[crate::probe::hit]
fn transform_changed(world: &mut World, e: Entity, fixed_time: bool, group: bool) {
    crate::entity::entity_tree_port::move_entity(world, e);
    crate::animal::brain::fire::move_entity(world, e);
    crate::entity::net_cache::invalidate(world, e);
    // TODO(exact): an NPC player outside dies (BasePlayer.OnInvalidPosition); this leaves it alive, sending
    let npc = world.get::<crate::npc::Npc>(e).is_some();
    if !npc && world.get::<crate::entity::groups::GlobalBroadcast>(e).is_none() && !crate::entity::valid_bounds::test(world, e) {
        crate::entity::kill::kill(world, e);
        return;
    }
    // DroppedItem.ShouldUpdateNetworkPosition: `!rB.isKinematic`
    let sends = !super::parented::is_kinematic(world, e);
    let now = world.resource::<SimTime>().seconds();
    if group && handler_runs(world) {
        crate::entity::position_net::try_schedule_update_network_group(world, e);
    } else if group {
        try_schedule_group_update(&mut world.entity_mut(e), now);
    }
    let time = crate::determinism::start::time(world);
    let stamp = if fixed_time { world.get_resource::<PhysicsClock>().map_or(time, |c| c.0) } else { time };
    if sends {
        send_position_at(world, e, stamp);
        super::valid_position::on_positional_network_update(world, e);
    }
    crate::animal::brain::food::transform_changed(world, e);
    crate::npc::navbuild::settle::transform_changed(world, e);
}

/// `e`'s tick run by its fixed step (`PositionTickFixedTime` with a rate under the step): `run`'s
/// schedule never takes it.
pub fn start_fixed_step(world: &mut World, e: Entity, rate: f32) {
    start_with(world, e, rate, true);
    if let Some(mut t) = world.get_mut::<PositionTick>(e) {
        t.next = f32::INFINITY;
    }
}

/// The fixed-time ticks ([`start_fixed_step`]: PhysX's boats, the cargo ship's escape boat, parachutes) in
/// `InvokeHandlerFixedTime.LateUpdate`'s slot, after the physics step: once per frame that ran a fixed step.
pub fn run_fixed_late(world: &mut World) {
    if crate::clocks::fixed::due_steps(world) == 0 {
        return;
    }
    let mut due: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable, &PositionTick), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, _, t)| t.next == f32::INFINITY).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    due.sort_unstable();
    for (_, e) in due {
        fixed_step(world, e);
    }
}

/// One fixed step's run of [`start_fixed_step`]'s tick; lockstep's fixed-time handler runs it in LateUpdate instead.
/// TODO(exact): `InvokeRepeatingFixedTime` taken as once per step (vanilla's RHIB at rate 0.05 sends one per step)
pub fn fixed_step(world: &mut World, e: Entity) {
    if on_handler(world, e) {
        return;
    }
    let Some(mut t) = world.get_mut::<PositionTick>(e) else { return };
    let (fixed, group) = (t.fixed_time, t.group);
    if tick(&mut t) {
        transform_changed(world, e, fixed, group);
    }
}
