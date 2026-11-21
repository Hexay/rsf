//! Small stashes (hiding) and door closers (taking one off its door).

use crate::base::flags::{RESERVED5};
use bevy_ecs::prelude::*;

use super::{Timer, timer};
use crate::deployable::ctx::{self, Rpc};
use crate::entity::groups::{Groups, SubscriberIndex, destroy_on};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::should_network_to;
use crate::entity::saved::LimitNetworking;
use crate::entity::Networkable;
use crate::gather::give::{GiveReason, give_item};
use crate::truth::ItemDefinitions;


/// `StashContainer.lastToggleTime`.
#[derive(Component, Debug, Clone, Copy)]
pub struct StashToggled(pub f32);

/// port: StashContainer.RPC_HideStash → SetHidden(true) — at most one toggle per 3 s;
/// `RemoveFromNetworkRange` in 3 s, the 3-day `Decay` kill, `Reserved5` (SendNetworkUpdate).
#[crate::probe::hit]
pub fn hide_stash(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::CanHideStash, rpc.player, e) {
        return Ok(());
    }
    let now = ctx::now(world);
    let recent = world.get::<StashToggled>(e).is_some_and(|t| now - t.0 < 3.0);
    if !recent && !ctx::has(world, e, RESERVED5) {
        ctx::invoke(world, e, timer(Timer::RemoveFromNetworkRange), 3.0);
        world.entity_mut(e).insert(StashToggled(now));
        let decay = crate::entity::invoke::Invoke::Kill(crate::entity::invoke_lockstep::kill::STASH_DECAY);
        crate::entity::invoke_lockstep::invoke(world, e, decay, 259_200.0);
        ctx::set(world, e, RESERVED5, true);
    }
    crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnStashHidden, e, rpc.player);
    Ok(())
}

/// port: StashContainer.RemoveFromNetworkRange — `limitNetworking`: destroyed on every viewer
/// that may no longer see it.
#[crate::probe::hit]
pub fn remove_from_network_range(world: &mut World, e: Entity) {
    if world.get::<LimitNetworking>(e).is_some() {
        return;
    }
    let Some(net) = world.get::<Networkable>(e).cloned() else { return };
    world.entity_mut(e).insert(LimitNetworking);
    let subs = net.group.map(|g| world.resource::<Groups>().subscribers(g).to_vec()).unwrap_or_default();
    let index = world.resource::<SubscriberIndex>().0.clone();
    let gone: Vec<_> = subs
        .into_iter()
        .filter(|c| index.get(c).is_some_and(|&v| !should_network_to(world, e, v)))
        .collect();
    if !gone.is_empty() {
        destroy_on(world, &gone, net.id);
    }
}

/// port: DoorCloser.RPC_Take — `CanInteract`, `CanBuild`, a door parent whose lock lets the
/// player: the closer's item given, `Kill()`.
#[crate::probe::hit]
pub fn door_closer_take(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (p, e) = (rpc.player, rpc.target);
    if !crate::loot::pickup::can_interact(world, p) || !crate::privilege::lookup::can_build(world, p) {
        return Ok(());
    }
    let Some(door) = crate::children::parent_of(world, e).filter(|&d| ctx::is(world, d, "Door")) else {
        return Ok(());
    };
    if !crate::base::lock::entity_lock_permission(world, door, p) {
        return Ok(());
    }
    let item = world
        .resource::<ItemDefinitions>()
        .by_name("door.closer")
        .map(|d| d.itemid)
        .and_then(|id| crate::item_create::create(world, id, 1));
    if let Some(item) = item {
        give_item(world, p, item, GiveReason::Generic);
    }
    crate::entity::kill::kill(world, e);
    Ok(())
}
