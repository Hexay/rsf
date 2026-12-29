//! `BaseEntity.NetworkPositionTick` run by lockstep's handlers for a non-player sender (players:
//! `super::position_tick`, physics bodies: `item_physics::net_position`): `transform.hasChanged`,
//! `ticksSinceStopped`, and `TransformChanged`'s `TryScheduleUpdateNetworkGroup` as a handler
//! invoke, and `ValidBounds.Test` → `OnInvalidPosition`; TODO `Query.Server.Move`. It sends no position:
//! a sender with a `PositionTick` does (bodies, animals, shopkeepers). TODO(exact): an NPC with a brain sends
//! once per move (`npc::brain`'s `sync_if`, sci2's `place`), without the six ticks after it.

use bevy_ecs::prelude::*;

use super::invoke_handler::{InvokeHandler, invoke_randomized};
use super::network::GROUP_UPDATE_DELAY;
use super::{Networkable, Transform};

pub const UPDATE_NETWORK_GROUP: &str = "BaseEntity.UpdateNetworkGroup";

/// `transform.hasChanged`'s source: the pose at the sender's last tick (`InvokeHandler::npt`).
/// Gotcha: as `position_tick::tick`, a write back to the same pose is no change.
type Pose = (crate::math::Vec3, crate::math::Vec3);

/// The sender's last pose and `ticksSinceStopped`, kept on the handler (a component would move
/// NPCs and vehicles into new archetypes: query order).
#[derive(Debug, Default, Clone, Copy)]
pub struct Tick {
    pose: Option<Pose>,
    stopped: u8,
    written: bool,
}

/// PhysX wrote the Transform of `e`'s awake Rigidbody this step, which ours doesn't simulate: `hasChanged` is set
/// though ours' pose stays put (nothing without the handler).
pub fn body_written(world: &mut World, e: Entity) {
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.npt.entry(e).or_default().written = true;
    }
}

/// port: BaseEntity.NetworkPositionTick — a physics body's runs its own state
/// (`net_position::handler_tick`); a player's is `position_tick`'s.
#[crate::probe::hit(vector = skip("lockstep handler state; vectors run position_tick_vector"))]
pub fn network_position_tick(world: &mut World, e: Entity) {
    if world.get::<super::player::Player>(e).is_some() || world.get::<crate::item_physics::net_position::PositionTick>(e).is_some() {
        crate::item_physics::net_position::handler_tick(world, e);
        return;
    }
    let pose = world.get::<Transform>(e).map(|t| (t.position, t.rotation));
    let Some(mut h) = world.get_resource_mut::<InvokeHandler>() else { return };
    let t = h.npt.entry(e).or_default();
    // Unity's flag starts set: the first tick always runs
    let changed = pose.is_some() && (pose != t.pose || t.written);
    (t.pose, t.written) = (pose, false);
    tick(world, e, changed);
}

/// `NetworkPositionTick`'s body with `transform.hasChanged` = `changed`, on the handler's
/// `ticksSinceStopped` (nothing without the handler).
pub fn tick(world: &mut World, e: Entity, changed: bool) {
    let Some(mut h) = world.get_resource_mut::<InvokeHandler>() else { return };
    let runs = super::position_tick::step(&mut h.npt.entry(e).or_default().stopped, changed);
    if runs {
        transform_changed(world, e);
    }
}

/// The handler's `ticksSinceStopped` for `e`; None without the handler or a tick.
pub fn ticks_since_stopped(world: &World, e: Entity) -> Option<u8> {
    world.get_resource::<InvokeHandler>()?.npt.get(&e).map(|t| t.stopped)
}

/// Sets the handler's `ticksSinceStopped` for `e`, installing an empty handler when there is none
/// (a vector's pre-state: `vector::scope` removes it again).
pub fn install_ticks_since_stopped(world: &mut World, e: Entity, n: u8) {
    let mut h = world.get_resource_or_insert_with(InvokeHandler::default);
    h.npt.entry(e).or_default().stopped = n;
}

/// port: BaseEntity.TransformChanged — `InvalidateNetworkCache`, then the group update
/// (`ShouldUpdateNetworkGroup` = `syncPosition`, true for every position ticker); outside
/// `ValidBounds` (not global), `OnInvalidPosition` instead.
#[crate::probe::hit(vector = skip("lockstep handler state"))]
pub(crate) fn transform_changed(world: &mut World, e: Entity) {
    super::entity_tree_port::move_entity(world, e);
    crate::animal::brain::fire::move_entity(world, e);
    if world.get::<Networkable>(e).is_some() {
        super::net_cache::invalidate(world, e);
        // NPC players die in `valid_bounds::kill_invalid_positions` (BasePlayer's override)
        if world.get::<super::groups::GlobalBroadcast>(e).is_none() && world.get::<crate::npc::Npc>(e).is_none() && !super::valid_bounds::test(world, e) {
            on_invalid_position(world, e);
            return;
        }
        try_schedule_update_network_group(world, e);
    }
    crate::animal::brain::food::transform_changed(world, e);
    crate::npc::navbuild::settle::transform_changed(world, e);
}

/// A loaded NPC's first `NetworkPositionTick`, in vanilla's boot frames before lockstep's start:
/// Unity's `hasChanged` starts set, so `TransformChanged` schedules the group update.
pub fn loaded_npc_first_tick(world: &mut World, e: Entity) {
    let npc = world.get::<Networkable>(e).and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("NPCPlayer"));
    if npc && crate::determinism::boot_queue::is_open(world) {
        try_schedule_update_network_group(world, e);
    }
}

/// port: BaseEntity.OnInvalidPosition — logged and killed (BasePlayer's override: `valid_bounds`).
#[crate::probe::hit(vector = skip("lockstep handler state"))]
pub(crate) fn on_invalid_position(world: &mut World, e: Entity) {
    let p = world.get::<Transform>(e).map(|t| t.position);
    tracing::debug!("valid_bounds: {:?} at {p:?} is outside the world; killed", world.get::<Networkable>(e).map(|n| n.id));
    super::kill::kill(world, e);
}

/// port: BaseEntity.TryScheduleUpdateNetworkGroup — the invoke is `InvokeHandler`'s; the flag is
/// `network::PendingGroupUpdate`'s, cleared as the invoke runs (`invoke_actions`).
#[crate::probe::hit(vector = skip("lockstep handler state; vectors run network::try_schedule_group_update"))]
pub(crate) fn try_schedule_update_network_group(world: &mut World, e: Entity) {
    if !super::network::is_calling_update_network_group(world, e) {
        invoke_randomized(world, e, UPDATE_NETWORK_GROUP, GROUP_UPDATE_DELAY, -1.0, 0.0);
        super::network::set_calling_invoked(world, e);
    }
}
