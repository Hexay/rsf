//! `JunkPileWater.junkpileWaterWorkQueue` (ServerMgr.Update, right after `lifeStoryQueue`): each
//! floating pile's `UpdateNearbyPlayers`. A pile joins at its first `EnqueueNearPlayersCheck` and
//! never leaves (nothing calls `Remove`); a killed pile's slot stays and `RunJob` skips it. Lockstep
//! only: the enqueue is an `InvokeHandler` action. The list and each pile's fields live in a
//! `net_cached` slot, not a resource or a later component insert (both reorder ids/archetypes).

use bevy_ecs::prelude::*;

use crate::deployable::small::junk_port::{self, JunkEffect, JunkInvoke, JunkPileWaterState};
use crate::entity::invoke_handler::{cancel_invoke, invoke_randomized};
use crate::entity::net_cached::{put_slot, take_slot};
use crate::entity::{NetId, NetIndex, Networkable, Transform, close_connections, invoke_fixed};

pub const ENQUEUE: &str = "JunkPileWater.EnqueueNearPlayersCheck";
const SITE: &str = "JunkPileWater.UpdateNearbyPlayers";
pub const UPDATE_MOVEMENT: &str = "JunkPileWater.UpdateMovementFixedTick";
/// `updateCullRange` of every junkpile_water prefab (entities.json; the class default is 16).
const UPDATE_CULL_RANGE: f32 = 96.0;
/// `BaseEntity.PositionTickRate` (JunkPile doesn't override it, nor `PositionTickFixedTime`).
const POSITION_TICK_RATE: f32 = 0.1;

/// One `workList` slot: the pile (by net uid: an `Entity` index is reused after a kill), its
/// `JunkPileWater` fields and `BaseEntity.syncPosition` (false on every junkpile_water prefab).
struct Slot {
    id: NetId,
    state: JunkPileWaterState,
    sync_position: bool,
    /// `baseRotation` once its first update set it.
    base_rotation: Option<rsf_physics::Quat>,
}

/// `PersistentObjectWorkQueue<IBudgetedFloatingEntity>.workList`, in `Add` order.
#[derive(Default)]
struct WorkList(Vec<Slot>);

/// port: JunkPileWater.EnqueueNearPlayersCheck → PersistentObjectWorkQueue.Add (`Contains`, then `ShouldAdd`).
#[crate::probe::hit]
pub fn enqueue_near_players_check(world: &mut World, pile: Entity) {
    let JunkEffect::EnqueueWorkQueue = junk_port::enqueue_near_players_check() else { return };
    let Some(id) = world.get::<Networkable>(pile).map(|n| n.id) else { return };
    let mut list = take_slot::<WorkList>(world);
    if !list.0.iter().any(|s| s.id == id) && junk_port::work_queue_should_add(true, true) {
        let state = JunkPileWaterState { update_cull_range: UPDATE_CULL_RANGE, ..Default::default() };
        list.0.push(Slot { id, state, sync_position: false, base_rotation: None });
    }
    put_slot(world, list);
}

/// port: JunkPileWater.UpdateMovementFixedTick
#[crate::probe::hit]
pub fn update_movement_fixed_tick(world: &mut World, pile: Entity) {
    let Some(id) = world.get::<Networkable>(pile).map(|n| n.id) else { return };
    if super::junk_sink::is_sinking(world, id) {
        return;
    }
    let mut list = take_slot::<WorkList>(world);
    if let Some(slot) = list.0.iter_mut().find(|s| s.id == id) {
        super::junk_buoyancy::update_movement(world, pile, &mut slot.base_rotation);
    }
    put_slot(world, list);
}

/// Vanilla's boot under det: `Time.time` is frozen through loading, so each pile's ServerInit
/// enqueue and one due `UpdateNearbyPlayers` (its boot-pinned draw) run before the start frame,
/// leaving `nextPlayerCheck` = start + 0.5–1 s; ours does that pass on the start list, in its order.
pub fn boot(world: &mut World) {
    if !crate::determinism::det(world) {
        return;
    }
    let piles: Vec<Entity> = world
        .get_resource::<crate::entity::invoke_handler::InvokeHandler>()
        .map(|h| h.listed_senders(ENQUEUE).collect())
        .unwrap_or_default();
    for pile in piles {
        enqueue_near_players_check(world, pile);
    }
    run_list(world);
}

/// The slot's live pile: `None` once killed (vanilla's `IsValid()` false; RunList's null check
/// passes a destroyed pile, so the slot stays and RunJob skips it).
fn resolve(world: &World, id: NetId) -> Option<Entity> {
    world.get_resource::<NetIndex>()?.0.get(&id).copied()
}

/// port: PersistentObjectWorkQueue.RunList for `junkpileWaterWorkQueue` — every slot from 0 (the
/// tap drains the whole list under det; `framebudgetms` is taken as never hit).
#[crate::probe::hit]
pub fn run_list(world: &mut World) {
    let mut list = take_slot::<WorkList>(world);
    for slot in &mut list.0 {
        run_job(world, slot);
    }
    put_slot(world, list);
}

/// port: JunkPileWater+JunkpileWaterWorkQueue.RunJob — the draw and the connection check run only
/// when `UpdateNearbyPlayers` gets past its `nextPlayerCheck`.
#[crate::probe::hit]
fn run_job(world: &mut World, slot: &mut Slot) {
    let Some(pile) = resolve(world, slot.id) else { return };
    let Some(pos) = world.get::<Transform>(pile).map(|t| t.position) else { return };
    let now = crate::determinism::start::time(world);
    let due = slot.state.next_player_check - now <= 0.0;
    let wait = if due { crate::rand::range(world, SITE, 0.5, 1.0) } else { 0.0 };
    let near = due && close_connections::has_close_connections(world, pos, slot.state.update_cull_range);
    for effect in junk_port::work_queue_run_job(&mut slot.state, true, true, now, |_, _| wait, |_| near) {
        apply(world, pile, slot, effect);
    }
}

fn apply(world: &mut World, pile: Entity, slot: &mut Slot, effect: JunkEffect) {
    match effect {
        JunkEffect::ToggleNetworkPositionTick(on) => toggle_network_position_tick(world, pile, slot, on),
        JunkEffect::InvokeRepeatingFixedTime(JunkInvoke::UpdateMovementFixedTick) => invoke_fixed::invoke_repeating_fixed_time(world, pile, UPDATE_MOVEMENT),
        JunkEffect::CancelInvokeFixedTime(JunkInvoke::UpdateMovementFixedTick) => invoke_fixed::cancel_invoke_fixed_time(world, pile, UPDATE_MOVEMENT),
        _ => {}
    }
}

/// port: BaseEntity.ToggleNetworkPositionTick — not fixed-time: `InvokeRandomized(NetworkPositionTick, …)` / `CancelInvoke`.
#[crate::probe::hit]
fn toggle_network_position_tick(world: &mut World, pile: Entity, slot: &mut Slot, on: bool) {
    if slot.sync_position == on {
        return;
    }
    slot.sync_position = on;
    let (method, initial, repeat, random) = crate::determinism::start_list::position_tick(POSITION_TICK_RATE);
    if on {
        invoke_randomized(world, pile, method, initial, repeat, random);
    } else {
        cancel_invoke(world, pile, method);
    }
}
