//! The Network schedule (`player.tickrate_sv`), in run order: group moves, subscriptions,
//! the snapshot queue, network updates, then EnterGame (`loading`). Vanilla runs these per
//! player every `Player.serverTickInterval` (BasePlayer.ServerUpdateParallel: UpdateSubscriptions
//! → ConnectedPlayersUpdate); positions go out every frame (Inbound schedule).

use bevy_ecs::prelude::*;
use rsf_net::{EntityPosition, GroupChange};

use super::groups::{Groups, Subscriber, SubscriberIndex, diff, leave_visibility, subscribe};
use super::player::{Player, flags, update_network_group};
use super::save::{send_snapshot, should_network_to};
use super::visibility::VisibilityGrid;
use super::{NetIndex, NetworkDirty, Networkable, PositionDirty, Transform};
use crate::net::{ConnId, Outbox, SendInfo, encode};
use crate::occlusion::Occlusion;
use crate::sim::SimTime;

/// `server.entitybatchtime`, seconds between subscription passes once loaded.
const ENTITY_BATCH_TIME: f32 = 1.0;
/// `server.entitybatchsize`: remove limit; the add limit is twice it.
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
    Has<PendingGroupUpdate>,
);

/// A scheduled `UpdateNetworkGroup`, due at `at` sim seconds.
#[derive(Component, Debug)]
pub struct PendingGroupUpdate {
    pub at: f32,
}

/// port: BaseEntity.TryScheduleUpdateNetworkGroup (the invoke firing)
pub fn update_network_groups(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(Entity, u64)> = world
        .query::<(Entity, &PendingGroupUpdate, &Networkable)>()
        .iter(world)
        .filter(|(_, p, _)| p.at <= now)
        .map(|(e, _, n)| (e, n.id.0))
        .collect();
    due.sort_by_key(|&(_, id)| id);
    for (e, _) in due {
        world.entity_mut(e).remove::<PendingGroupUpdate>();
        if world.get::<Player>(e).is_some() {
            update_network_group(world, e);
        } else {
            super::regroup::update_world_entity_group(world, e);
        }
    }
}

/// port: BasePlayer.UpdateSubscriptions + Networkable.UpdateSubscriptions — unlimited while
/// receiving the snapshot, else batch-limited once per `entitybatchtime`.
pub fn update_subscriptions(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    for e in subscribers_in_order(world) {
        let (Some(sub), Some(p), Some(group)) = (
            world.get::<Subscriber>(e),
            world.get::<Player>(e),
            world.get::<Networkable>(e).and_then(|n| n.group),
        ) else {
            continue;
        };
        if !sub.update {
            continue;
        }
        let (mut remove_limit, mut add_limit) = if p.has(flags::RECEIVING_SNAPSHOT) {
            (usize::MAX, usize::MAX)
        } else if now > sub.last_subscription_tick + ENTITY_BATCH_TIME {
            (ENTITY_BATCH_SIZE, ENTITY_BATCH_SIZE * 2)
        } else {
            continue;
        };
        let wanted = world.resource::<VisibilityGrid>().visible_from_far(group);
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
                s.subscribed.retain(|&x| x != g);
            }
            leave_visibility(&mut world.resource_mut::<Outbox>(), conn, g);
        }
        for g in added {
            if add_limit == 0 {
                again = true;
                continue;
            }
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
}

/// port: BasePlayer.SendEntitySnapshots — flush up to a batch of each viewer's SnapshotQueue.
pub fn send_snapshot_queue(world: &mut World) {
    for viewer in subscribers_in_order(world) {
        let batch = match world.get::<Player>(viewer) {
            Some(p) if p.has(flags::RECEIVING_SNAPSHOT) => UPDATE_BATCH_SPAWN,
            Some(_) => UPDATE_BATCH,
            None => continue,
        };
        let Some(mut sub) = world.get_mut::<Subscriber>(viewer) else {
            continue;
        };
        let n = batch.min(sub.snapshot_queue.len());
        let ids: Vec<_> = sub.snapshot_queue.drain(..n).collect();
        for id in ids {
            if let Some(&target) = world.resource::<NetIndex>().0.get(&id) {
                send_snapshot(world, viewer, target);
            }
        }
    }
}

/// port: BasePlayer.SendEntityUpdate (networkQueue Update) — every `SendNetworkUpdate` since the
/// last run goes out now, so a flag change in EnterGame reaches clients one run later (vanilla:
/// ConnectedPlayersUpdate sends entity updates before EnterGame, BasePlayer.cs:11108-11119).
pub fn send_network_updates(world: &mut World) {
    let mut dirty: Vec<(Entity, u64)> = world
        .query_filtered::<(Entity, &Networkable), With<NetworkDirty>>()
        .iter(world)
        .map(|(e, n)| (e, n.id.0))
        .collect();
    dirty.sort_by_key(|&(_, id)| id);
    for (e, _) in dirty {
        world.entity_mut(e).remove::<NetworkDirty>();
        send_network_update_immediate(world, e);
    }
}

/// port: BaseNetworkable.SendNetworkUpdateImmediate — the snapshot to every subscriber of its
/// group, now.
pub fn send_network_update_immediate(world: &mut World, e: Entity) {
    let Some(g) = world.get::<Networkable>(e).and_then(|n| n.group) else {
        return;
    };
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
}

/// port: BasePlayer.NetworkPositionTick → SendNetworkPositions — every frame (Inbound), for
/// players whose tick moved or turned them (FinalizeTickParallel's `toBroadcastIndices`, not
/// gated on `serverTickInterval`), EntityPosition to the group's subscribers, the owner
/// included (with server occlusion: its `unoccludedSubscribers`), ReliableUnordered + Immediate.
/// Each also `TryScheduleUpdateNetworkGroup`s — a turn alone starts the 5 s group invoke too.
pub fn send_network_positions(
    mut commands: Commands,
    moved: Query<MovedPlayer, With<PositionDirty>>,
    groups: Res<Groups>,
    occl: Option<Res<Occlusion>>,
    time: Res<SimTime>,
    mut outbox: ResMut<Outbox>,
) {
    let mut moved: Vec<_> = moved.iter().collect();
    moved.sort_by_key(|(_, n, _, _, _)| n.id);
    for (e, net, tf, p, scheduled) in moved {
        commands.entity(e).remove::<PositionDirty>();
        if !scheduled {
            commands.entity(e).insert(PendingGroupUpdate {
                at: time.seconds() + GROUP_UPDATE_DELAY,
            });
        }
        let Some(g) = net.group else { continue };
        let to = occl
            .as_ref()
            .filter(|_| crate::occlusion::supports(p))
            .and_then(|o| o.unoccluded(net.id.0))
            .unwrap_or(groups.subscribers(g));
        send_position(&mut outbox, to, net, tf, time.seconds());
    }
}

/// port: BaseNetworkable.SendNetworkUpdate_Position — one EntityPosition to the group, now.
pub fn send_network_update_position(world: &mut World, e: Entity) {
    let now = world.resource::<SimTime>().seconds();
    send_position_at(world, e, now);
}

/// `SendNetworkUpdate_Position` with the entity's `GetNetworkTime` — to the subscribers it
/// `ShouldNetworkTo` (server occlusion).
pub fn send_position_at(world: &mut World, e: Entity, time: f32) {
    let (Some(net), Some(tf)) = (
        world.get::<Networkable>(e).cloned(),
        world.get::<Transform>(e).copied(),
    ) else {
        return;
    };
    let Some(g) = net.group else { return };
    let occluded = world.get::<Player>(e).is_some();
    let to: Vec<ConnId> = {
        let index = &world.resource::<SubscriberIndex>().0;
        world
            .resource::<Groups>()
            .subscribers(g)
            .iter()
            .copied()
            .filter(|c| !occluded || index.get(c).is_none_or(|&v| should_network_to(world, e, v)))
            .collect()
    };
    send_position(&mut world.resource_mut::<Outbox>(), &to, &net, &tf, time);
}

fn send_position(outbox: &mut Outbox, to: &[ConnId], net: &Networkable, tf: &Transform, time: f32) {
    let msg = EntityPosition {
        id: net.id.0,
        position: tf.position.proto(),
        rotation: tf.rotation.proto(),
        time,
        parent: None,
    };
    if let Some(data) = encode(&msg) {
        outbox.broadcast(to.iter().copied(), &data, SendInfo::IMMEDIATE_UNORDERED);
    }
}

/// port: BaseNetworkable.SendNetworkGroupChange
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
