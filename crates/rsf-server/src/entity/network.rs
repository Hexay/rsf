//! Group moves (Network schedule), per-player subscriptions (each player's update, `admission`),
//! immediate updates, positions (every frame) and group changes.

use bevy_ecs::prelude::*;
use rsf_net::{EntityPosition, GroupChange};

use super::groups::{Groups, Subscriber, SubscriberIndex, diff, leave_visibility, subscribe};
use super::player::{Player, flags, update_network_group};
use super::save::{send_snapshot, should_network_to};
use super::visibility::VisibilityGrid;
use super::{Networkable, PositionDirty, Transform};
use crate::clocks::grid;
use crate::math::Vec3;
use crate::net::{ConnId, Outbox, SendInfo, encode};
use crate::occlusion::Occlusion;
use crate::sim::SimTime;

/// `server.entitybatchtime`, seconds between subscription passes once loaded.
const ENTITY_BATCH_TIME: f32 = 1.0;
/// `server.entitybatchsize`: add limit; the remove limit is twice it.
const ENTITY_BATCH_SIZE: usize = 100;
/// `server.updatebatchspawn` / `server.updatebatch`: snapshots per pass while loading / after.
const UPDATE_BATCH_SPAWN: usize = 1024;
const UPDATE_BATCH: usize = 512;
/// `BaseEntity.TryScheduleUpdateNetworkGroup` invokes `UpdateNetworkGroup` this long after a move.
pub const GROUP_UPDATE_DELAY: f32 = 5.0;

type MovedPlayer = (
    Entity,
    &'static Networkable,
    &'static Transform,
    &'static Player,
    Option<&'static PendingGroupUpdate>,
);

/// `isCallingUpdateNetworkGroup` (`calling`) for every entity, and its invoke's due time `at` when
/// `update_network_groups` runs it; `None`: a lockstep sender's, whose invoke is `InvokeHandler`'s
/// (`position_net`). A direct `UpdateNetworkGroup` clears `calling` without cancelling the
/// invoke, so the next move reschedules it (`Invoke` of a queued action replaces its time).
#[derive(Component, Debug)]
pub struct PendingGroupUpdate {
    pub at: Option<f32>,
    pub calling: bool,
}

/// `isCallingUpdateNetworkGroup`.
pub fn is_calling_update_network_group(world: &World, e: Entity) -> bool {
    calling(world.get::<PendingGroupUpdate>(e))
}

fn calling(p: Option<&PendingGroupUpdate>) -> bool {
    p.is_some_and(|p| p.calling)
}

/// port: BaseEntity.TryScheduleUpdateNetworkGroup — a player's under lockstep is its handler's invoke.
#[crate::probe::hit(vector = super::position_tick_vector::try_schedule_update_network_group)]
pub fn try_schedule_group_update(ent: &mut EntityWorldMut, now: f32) {
    if calling(ent.get::<PendingGroupUpdate>()) {
        return;
    }
    if ent.contains::<Player>() && ent.world().contains_resource::<super::invoke_handler::InvokeHandler>() {
        let e = ent.id();
        return ent.world_scope(|w| super::position_net::try_schedule_update_network_group(w, e));
    }
    let at = grid::invoke_at(ent.world(), GROUP_UPDATE_DELAY).unwrap_or(now + GROUP_UPDATE_DELAY);
    ent.insert(PendingGroupUpdate { at: Some(at), calling: true });
}

/// A lockstep sender's `isCallingUpdateNetworkGroup = true` beside its `InvokeHandler` invoke (`position_net`).
pub fn set_calling_invoked(world: &mut World, e: Entity) {
    match world.get_mut::<PendingGroupUpdate>(e) {
        Some(mut p) => p.calling = true,
        None => {
            world.entity_mut(e).insert(PendingGroupUpdate { at: None, calling: true });
        }
    }
}

/// `UpdateNetworkGroup`'s `isCallingUpdateNetworkGroup = false` (the invoke stays queued).
pub fn group_update_ran(world: &mut World, e: Entity) {
    if let Some(mut p) = world.get_mut::<PendingGroupUpdate>(e) {
        p.calling = false;
    }
}

/// port: BaseEntity.TryScheduleUpdateNetworkGroup (the invoke firing)
#[crate::probe::hit(vector = skip("the invoke firing; vectors run try_schedule_group_update"))]
pub fn update_network_groups(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let reach = now + super::group_pins::GUARD;
    let mut due: Vec<(Entity, u64, f32)> = super::net_cached::with_query::<(Entity, &PendingGroupUpdate, &Networkable), (), _>(world, |q, w| {
        q.iter(w).filter_map(|(e, p, n)| p.at.filter(|&at| at <= reach).map(|at| (e, n.id.0, at))).collect()
    });
    due.sort_by_key(|&(_, id, _)| id);
    for (e, _, at) in due {
        let player = world.get::<Player>(e).is_some();
        let ready = if player { super::group_pins::invoke_due(world, e, at) } else { at <= now };
        if !ready {
            continue;
        }
        world.entity_mut(e).remove::<PendingGroupUpdate>();
        if player {
            update_network_group(world, e);
        } else {
            super::regroup::update_world_entity_group(world, e);
        }
    }
}

/// port: BasePlayer.UpdateSubscriptions — one player, at its
/// update (`admission`): unlimited while receiving the snapshot, else batch-limited once per
/// `entitybatchtime`.
/// port: Networkable.UpdateSubscriptions(int,int)
#[crate::probe::hit]
pub fn update_subscriptions_of(world: &mut World, e: Entity) {
    let now = world.resource::<SimTime>().seconds();
    let (Some(sub), Some(p), Some(group)) = (
        world.get::<Subscriber>(e),
        world.get::<Player>(e),
        world.get::<Networkable>(e).and_then(|n| n.group),
    ) else {
        return;
    };
    if !sub.update {
        return;
    }
    let since = now - sub.last_subscription_tick - ENTITY_BATCH_TIME;
    let batch_due = super::admission::pinned_tie(world, e, since).unwrap_or(now > sub.last_subscription_tick + ENTITY_BATCH_TIME);
    let (mut remove_limit, mut add_limit) = if p.has(flags::RECEIVING_SNAPSHOT) {
        (usize::MAX, usize::MAX)
    } else if batch_due {
        // Gotcha: vanilla passes its two limit lists swapped into `Networkable.UpdateSubscriptions`.
        (ENTITY_BATCH_SIZE * 2, ENTITY_BATCH_SIZE)
    } else {
        return;
    };
    let wanted = world.resource::<VisibilityGrid>().visible_from_far(group);
    let wanted = super::secondary::add_secondary(world, e, wanted);
    let (added, removed) = diff(&sub.subscribed, &wanted);
    let conn = sub.conn;
    let receiving = p.has(flags::RECEIVING_SNAPSHOT);
    let mut again = false;
    for g in removed {
        if remove_limit == 0 {
            again = true;
            continue;
        }
        remove_limit = remove_limit.saturating_sub(world.resource::<Groups>().members(g).len());
        world.resource_mut::<Groups>().unsubscribe(g, conn);
        if let Some(mut s) = world.get_mut::<Subscriber>(e) {
            super::groups::list_hash_set_remove(&mut s.subscribed, g);
        }
        leave_visibility(&mut world.resource_mut::<Outbox>(), conn, g);
    }
    for g in added {
        if add_limit == 0 {
            again = true;
            continue;
        }
        crate::animal::puppet::unhide_entering(world, g);
        add_limit = add_limit.saturating_sub(world.resource::<Groups>().members(g).len());
        subscribe(world, e, g);
    }
    if let Some(mut s) = world.get_mut::<Subscriber>(e) {
        s.update = again;
        if !receiving {
            s.last_subscription_tick = now;
        }
    }
}

/// `server.updatebatchspawn` while receiving the snapshot, else `server.updatebatch`.
pub(crate) fn update_batch(p: &Player) -> usize {
    if p.has(flags::RECEIVING_SNAPSHOT) { UPDATE_BATCH_SPAWN } else { UPDATE_BATCH }
}

/// `SendNetworkUpdate()` at its call site: the entity marked for admission's per-subscriber
/// `QueueUpdate` (`queue_network_updates`, the tagged port), and its `GetSubscribers` read where vanilla
/// reads it, past the loading and no-net guards.
pub fn send_network_update(world: &mut World, e: Entity) {
    if world.get::<Networkable>(e).is_none() {
        return;
    }
    if !world.contains_resource::<crate::stability::LoadingSave>() {
        let _ = super::transfer_port::get_subscribers(world, e);
    }
    world.entity_mut(e).insert(super::NetworkDirty);
}

/// port: BaseNetworkable.SendNetworkUpdateImmediate — the cache invalidated, the snapshot to every
/// subscriber of its group, now.
#[crate::probe::hit]
pub fn send_network_update_immediate(world: &mut World, e: Entity) {
    super::rust_log::log_entry(world, e, super::rust_log::EntryType::Network, 3, &|| "SendNetworkUpdateImmediate".into());
    super::net_cache::invalidate(world, e);
    crate::plugins::hooks::entity_spawned(world, e);
    super::global::spawn_finished(world, e);
    let Some(g) = world.get::<Networkable>(e).and_then(|n| n.group) else { return };
    let viewers: Vec<Entity> = {
        let index = &world.resource::<SubscriberIndex>().0;
        world
            .resource::<Groups>()
            .subscribers(g)
            .iter()
            .filter_map(|c| index.get(c).copied())
            .collect()
    };
    for viewer in viewers {
        send_snapshot(world, viewer, e);
    }
    crate::vehicle::track_sends::on_immediate(world, e);
    crate::deployable::signs::frame_io::on_send_network_update(world, e);
    crate::vehicle::car_body_detach::on_send_network_update(world, e);
}

/// port: BasePlayer.NetworkPositionTick → SendNetworkPositions — every frame (Inbound), for
/// players whose tick moved or turned them (FinalizeTickParallel's `toBroadcastIndices`, not
/// gated on `serverTickInterval`), EntityPosition to the group's subscribers, the owner
/// included (with server occlusion: its `unoccludedSubscribers`), stalled ones left out,
/// ReliableUnordered + Immediate. Each also `TryScheduleUpdateNetworkGroup`s — a turn alone starts
/// the 5 s group invoke too.
/// TODO(exact): each one's `NpcFireManager.Move` (a burning player's fire stays where it was added).
#[crate::probe::hit]
pub fn send_network_positions(world: &mut World) {
    let time = world.resource::<SimTime>();
    let stamp = crate::determinism::start::frame_time_of(world.get_resource(), time);
    let due = grid::invoke_at(world, GROUP_UPDATE_DELAY).unwrap_or(time.seconds() + GROUP_UPDATE_DELAY);
    let mut moved = super::net_cached::with_query::<MovedPlayer, With<PositionDirty>, _>(world, |q, world| {
        let sends = q.iter(world).map(|(e, net, tf, p, pending)| {
            let at = crate::parent::network_position(p, tf);
            (e, net.clone(), at, p.view_angles, crate::occlusion::supports(p), calling(pending))
        });
        sends.collect::<Vec<_>>()
    });
    moved.sort_by_key(|(_, n, ..)| n.id);
    for (e, net, at, view_angles, occluded, calling) in moved {
        world.entity_mut(e).remove::<PositionDirty>();
        if !calling {
            world.entity_mut(e).insert(PendingGroupUpdate { at: Some(due), calling: true });
        }
        let Some(g) = net.group else { continue };
        let occl = world.get_resource::<Occlusion>().filter(|_| occluded);
        let seen_by = occl.and_then(|o| o.unoccluded(net.id.0));
        let mut to = seen_by.unwrap_or(world.resource::<Groups>().subscribers(g)).to_vec();
        to.retain(|c| {
            let viewer = world.resource::<SubscriberIndex>().0.get(c).copied();
            !viewer.is_some_and(|v| super::player_stall::is_stalled(world, v))
        });
        send_position(&mut world.resource_mut::<Outbox>(), &to, &net, at, view_angles, stamp);
    }
}

/// port: BaseNetworkable.SendNetworkUpdate_Position — one EntityPosition to the group, now.
#[crate::probe::hit]
pub fn send_network_update_position(world: &mut World, e: Entity) {
    super::rust_log::log_entry(world, e, super::rust_log::EntryType::Network, 3, &|| "SendNetworkUpdate_Position".into());
    let now = crate::determinism::start::time(world);
    send_position_at(world, e, now);
}

/// `SendNetworkUpdate_Position` with the entity's `GetNetworkTime` — to the subscribers it
/// `ShouldNetworkTo` (server occlusion) that aren't stalled.
pub fn send_position_at(world: &mut World, e: Entity, time: f32) {
    let (Some(net), Some(tf)) = (
        world.get::<Networkable>(e).cloned(),
        world.get::<Transform>(e).copied(),
    ) else {
        return;
    };
    let Some(g) = net.group else { return };
    let occluded = world.get::<Player>(e).is_some();
    let subs: Vec<(ConnId, Option<Entity>)> = {
        let index = &world.resource::<SubscriberIndex>().0;
        world.resource::<Groups>().subscribers(g).iter().map(|c| (*c, index.get(c).copied())).collect()
    };
    let mut to = Vec::with_capacity(subs.len());
    for (c, v) in subs {
        let Some(v) = v else { continue };
        if (!occluded || should_network_to(world, e, v)) && !super::player_stall::is_stalled(world, v) {
            to.push(c);
        }
    }
    let p = world.get::<Player>(e);
    let (at, rot) = match (p, parented_pose(world, e)) {
        (Some(p), _) => (crate::parent::network_position(p, &tf), p.network_rotation()),
        (None, Some(local)) => local,
        (None, None) => ((tf.position, None), tf.rotation),
    };
    let rot = crate::npc::shopkeeper::network_rotation(world, e).unwrap_or(rot);
    send_position(&mut world.resource_mut::<Outbox>(), &to, &net, at, rot, time);
}

/// A `Parented` non-player's `localPosition`, parent id and `localRotation.eulerAngles`.
fn parented_pose(world: &World, e: Entity) -> Option<((Vec3, Option<u64>), Vec3)> {
    let p = world.get::<crate::weapons::world_object::Parented>(e)?;
    let uid = world.get::<Networkable>(p.parent)?.id.0;
    Some(((p.local_pos.into(), Some(uid)), crate::math::unity::euler_angles(p.local_rot).into()))
}

/// `at`: the local position and the parent's id while parented.
fn send_position(outbox: &mut Outbox, to: &[ConnId], net: &Networkable, at: (Vec3, Option<u64>), rot: Vec3, time: f32) {
    let msg = EntityPosition {
        id: net.id.0,
        position: at.0.proto(),
        rotation: rot.proto(),
        time,
        parent: at.1,
    };
    if let Some(data) = encode(&msg) {
        outbox.broadcast(to.iter().copied(), &data, SendInfo::IMMEDIATE_UNORDERED);
    }
}

/// port: BaseNetworkable.SendNetworkGroupChange
#[crate::probe::hit]
pub fn send_network_group_change(world: &mut World, e: Entity) {
    let Some(net) = world.get::<Networkable>(e).cloned() else {
        return;
    };
    let Some(g) = net.group else { return };
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    if let Some(data) = encode(&GroupChange {
        id: net.id.0,
        group: g,
    }) {
        world
            .resource_mut::<Outbox>()
            .broadcast(subs, &data, SendInfo::RELIABLE);
    }
}

/// Subscribing players ordered by connection: the deterministic iteration order for all passes.
pub(crate) fn subscribers_in_order(world: &World) -> Vec<Entity> {
    let mut v: Vec<_> = world
        .resource::<SubscriberIndex>()
        .0
        .iter()
        .map(|(&c, &e)| (c, e))
        .collect();
    v.sort_by_key(|&(c, _)| c);
    v.into_iter().map(|(_, e)| e).collect()
}
