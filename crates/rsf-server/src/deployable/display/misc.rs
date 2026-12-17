//! Small stashes (hiding) and door closers (taking one off its door).

use crate::base::flags::{RESERVED5};
use crate::deployable::small::sail_stash_port as stash_port;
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

/// port: StashContainer.RPC_HideStash → SetHidden(true).
#[crate::probe::hit]
pub fn hide_stash(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::CanHideStash, rpc.player, e) {
        return Ok(());
    }
    let mut s = stash(world, e, ctx::flags(world, e));
    set_hidden(world, e, &mut s, true);
    crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnStashHidden, e, rpc.player);
    Ok(())
}

/// StashContainer.ServerInit's `SetHidden(false)`.
pub fn stash_server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "StashContainer") {
        return;
    }
    // vanilla's ServerInit runs before Load: the saved Reserved5 isn't there yet
    let mut s = stash(world, e, 0);
    let fx = stash_port::stash_server_init(&mut s, ctx::now(world));
    apply(world, e, &s, fx);
}

fn stash(world: &World, e: Entity, flags: i32) -> stash_port::Stash {
    stash_port::Stash {
        flags,
        last_toggle_time: world.get::<StashToggled>(e).map_or(0.0, |t| t.0),
        limit_networking: world.get::<LimitNetworking>(e).is_some(),
        remove_invoking: ctx::is_invoking(world, e, timer(Timer::RemoveFromNetworkRange)),
    }
}

/// StashContainer.SetHidden on `e`. TODO(exact): `lastToggleTime` is `realtimeSinceStartup`, ours `Time.time`.
fn set_hidden(world: &mut World, e: Entity, s: &mut stash_port::Stash, hidden: bool) {
    let fx = stash_port::set_hidden(s, hidden, ctx::now(world));
    apply(world, e, s, fx);
}

fn apply(world: &mut World, e: Entity, s: &stash_port::Stash, fx: Vec<stash_port::StashEffect>) {
    use stash_port::StashEffect as F;
    for f in fx {
        match f {
            F::InvokeRemoveFromNetworkRange => ctx::invoke(world, e, timer(Timer::RemoveFromNetworkRange), 3.0),
            F::CancelRemoveFromNetworkRange => ctx::cancel(world, e, timer(Timer::RemoveFromNetworkRange)),
            F::SendNetworkUpdateImmediate => {
                world.entity_mut(e).remove::<LimitNetworking>();
                ctx::update_now(world, e);
            }
            F::InvokeDecay => {
                world.entity_mut(e).insert(StashToggled(s.last_toggle_time));
                let decay = crate::entity::invoke::Invoke::Kill(crate::entity::invoke_lockstep::kill::STASH_DECAY);
                crate::entity::invoke_lockstep::invoke(world, e, decay, 259_200.0);
            }
            F::SendNetworkUpdate => ctx::set(world, e, RESERVED5, s.flags & RESERVED5 != 0),
        }
    }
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
