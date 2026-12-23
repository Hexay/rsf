//! Small stashes: hiding, the players near one and the look that digs it up. A hidden stash is in
//! Limbo (`limitNetworking`); its trigger and `BasePlayer.nearbyStashes` are not saved.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3};

use super::{Timer, timer};
use crate::base::flags::RESERVED5;
use crate::deployable::ctx::{self, Rpc};
use crate::deployable::small::sail_stash_port as port;
use crate::entity::bounds::{eyes_position, position};
use crate::entity::groups::{Groups, SubscriberIndex, destroy_on};
use crate::entity::net_cached::{net_cached, put_slot, take_slot};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::should_network_to;
use crate::entity::saved::LimitNetworking;
use crate::entity::trigger_frame::prefab_trigger;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::loot::LootInventory;
use crate::math::unity::{distance_v, dot_v, normalized_v, sub_v};
use crate::physics::Physics;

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
    set_hidden(world, e, true);
    crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnStashHidden, e, rpc.player);
    Ok(())
}

/// StashContainer.ServerInit's `SetHidden(false)`.
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "StashContainer") {
        return;
    }
    // vanilla's ServerInit runs before Load: the saved Reserved5 isn't there yet
    let mut s = state(world, e, 0);
    let fx = port::stash_server_init(&mut s, crate::sim::realtime(world));
    apply(world, e, &s, fx);
}

/// port: StashContainer.PostServerLoad — no `Decay`: only a toggle queues it.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, e: Entity) {
    if ctx::is(world, e, "StashContainer") && is_hidden(world, e) {
        remove_from_network_range(world, e);
    }
}

/// port: StashContainer.IsHidden
#[crate::probe::hit]
pub fn is_hidden(world: &World, e: Entity) -> bool {
    ctx::has(world, e, RESERVED5)
}

fn state(world: &World, e: Entity, flags: i32) -> port::Stash {
    port::Stash {
        flags,
        last_toggle_time: world.get::<StashToggled>(e).map_or(0.0, |t| t.0),
        limit_networking: world.get::<LimitNetworking>(e).is_some(),
        remove_invoking: ctx::is_invoking(world, e, timer(Timer::RemoveFromNetworkRange)),
    }
}

fn set_hidden(world: &mut World, e: Entity, hidden: bool) {
    let mut s = state(world, e, ctx::flags(world, e));
    let fx = port::set_hidden(&mut s, hidden, crate::sim::realtime(world));
    apply(world, e, &s, fx);
}

fn apply(world: &mut World, e: Entity, s: &port::Stash, fx: Vec<port::StashEffect>) {
    use port::StashEffect as F;
    for f in fx {
        match f {
            F::InvokeRemoveFromNetworkRange => ctx::invoke(world, e, timer(Timer::RemoveFromNetworkRange), 3.0),
            F::CancelRemoveFromNetworkRange => ctx::cancel(world, e, timer(Timer::RemoveFromNetworkRange)),
            F::SendNetworkUpdateImmediate => {
                world.entity_mut(e).remove::<LimitNetworking>();
                crate::entity::regroup::update_world_entity_group(world, e);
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

/// port: StashContainer.RemoveFromNetworkRange — `limitNetworking`: destroyed on every viewer that may
/// no longer see it (`OnNetworkLimitStart`), then once more as its group becomes Limbo.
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
    crate::entity::regroup::update_world_entity_group(world, e);
}

/// `BasePlayer.NearbyStash`: net id and `LookingAtTime`.
struct NearbyStash {
    stash: u64,
    looking_at: f32,
}

#[derive(Default)]
struct Nearby {
    /// `TriggerStashPlayer.entityContents` per stash.
    contents: BTreeMap<u64, Vec<u64>>,
    /// `BasePlayer.nearbyStashes` per player.
    players: BTreeMap<u64, Vec<NearbyStash>>,
}

struct Stashes(Vec<(u64, Entity)>);

fn stashes(world: &mut World) -> Stashes {
    let all: Vec<_> =
        world.query_filtered::<(Entity, &Networkable), With<LootInventory>>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    let mut of: Vec<_> = all.into_iter().filter(|&(_, e)| ctx::is(world, e, "StashContainer")).collect();
    of.sort_unstable();
    Stashes(of)
}

fn entity(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

/// port: TriggerStashPlayer.OnEntityEnter
/// port: TriggerStashPlayer.OnEntityLeave
/// At each physics step. TODO(exact): several entering in one step do so in PhysX's pair order, ours in
/// net id order.
#[crate::probe::hit]
pub fn trigger_step(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let stashes = net_cached(world, (), stashes);
    let mut near = take_slot::<Nearby>(world);
    if stashes.0.is_empty() && near.contents.is_empty() {
        return;
    }
    let phys = world.resource::<Physics>().clone();
    let gone: Vec<u64> = near.contents.keys().filter(|id| stashes.0.binary_search_by_key(id, |(s, _)| s).is_err()).copied().collect();
    for id in gone {
        for player in near.contents.remove(&id).unwrap_or_default() {
            remove_nearby_stash(world, &mut near, player, id);
        }
    }
    for &(id, e) in &stashes.0 {
        let Some((volume, mask)) = prefab_trigger(world, e, "TriggerStashPlayer") else { continue };
        let mut now = phys.world.overlap_owners(&volume, &QueryFilter::mask(mask));
        now.retain(|&o| entity(world, o).is_some_and(|p| ctx::is(world, p, "BasePlayer")));
        now.sort_unstable();
        let before = near.contents.insert(id, now.clone()).unwrap_or_default();
        for &player in before.iter().filter(|p| !now.contains(p)) {
            remove_nearby_stash(world, &mut near, player, id);
        }
        for &player in now.iter().filter(|p| !before.contains(p)) {
            add_nearby_stash(world, &mut near, player, id);
        }
    }
    put_slot(world, near);
}

/// port: BasePlayer.AddNeabyStash
#[crate::probe::hit]
fn add_nearby_stash(world: &mut World, near: &mut Nearby, player: u64, stash: u64) {
    let list = near.players.entry(player).or_default();
    if list.iter().any(|n| n.stash == stash) {
        return;
    }
    if list.is_empty()
        && let Some(p) = entity(world, player)
    {
        let rate = detection_rate(world);
        ctx::invoke_repeating(world, p, timer(Timer::CheckStashReveal), 0.0, rate);
    }
    list.push(NearbyStash { stash, looking_at: 0.0 });
}

/// port: BasePlayer.RemoveNearbyStash
#[crate::probe::hit]
fn remove_nearby_stash(world: &mut World, near: &mut Nearby, player: u64, stash: u64) {
    let Some(list) = near.players.get_mut(&player) else { return };
    if let Some(i) = list.iter().position(|n| n.stash == stash) {
        list.remove(i);
    }
    if list.is_empty() {
        near.players.remove(&player);
        if let Some(p) = entity(world, player) {
            ctx::cancel(world, p, timer(Timer::CheckStashReveal));
        }
    }
}

/// `StashContainer.PlayerDetectionTickRate`
fn detection_rate(world: &World) -> f32 {
    let v = world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get("stash.reveal_tick_rate"));
    v.and_then(rsf_vectors::cs_parse::single).unwrap_or(0.5)
}

/// A serialized field of `e`'s prefab, else its initializer.
fn field(world: &World, e: Entity, name: &str, init: f32) -> f32 {
    ctx::prefab(world, e).and_then(|p| p.consts.get(name)?.as_f64()).map_or(init, |v| v as f32)
}

/// port: StashContainer.PlayerInRange
#[crate::probe::hit]
fn player_in_range(world: &World, e: Entity, player: Entity) -> bool {
    let (Some(at), Some(feet)) = (position(world, e), position(world, player)) else { return false };
    if distance_v(at, feet) > field(world, e, "uncoverRange", 3.0) {
        return false;
    }
    let to: Vec3 = normalized_v(sub_v(at, eyes_position(world, player)));
    dot_v(crate::combat::player::body_forward(world, player), to) > 0.95
}

/// port: BasePlayer.CheckStashRevealInvoke — a dead entry's removal skips the one after it.
#[crate::probe::hit]
pub fn check_stash_reveal(world: &mut World, player: Entity) {
    let Some(id) = world.get::<Networkable>(player).map(|n| n.id.0) else { return };
    let rate = detection_rate(world);
    ctx::rearm(world, player, timer(Timer::CheckStashReveal), rate);
    let mut near = take_slot::<Nearby>(world);
    let mut i = 0;
    while let Some(n) = near.players.get_mut(&id).and_then(|l| l.get_mut(i)) {
        i += 1;
        let Some(e) = entity(world, n.stash) else {
            near.players.get_mut(&id).map(|l| l.remove(i - 1));
            continue;
        };
        if is_hidden(world, e) && player_in_range(world, e, player) {
            n.looking_at += rate;
            if n.looking_at >= field(world, e, "uncoverTime", 2.0) {
                set_hidden(world, e, false);
            }
        } else {
            n.looking_at = 0.0;
        }
    }
    put_slot(world, near);
}
