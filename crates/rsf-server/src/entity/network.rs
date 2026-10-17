//! The Network schedule (`server.tickrate`), in run order: group moves, subscriptions, the
//! snapshot queue, EnterGame, network updates, positions. Vanilla runs these per frame from
//! `BasePlayer.ServerUpdate`/`ConnectedPlayersUpdate`; batching them per network tick keeps
//! their order.

use bevy_ecs::prelude::*;
use rsf_net::{EntityPosition, GroupChange};

use super::groups::{
    Groups, Subscriber, SubscriberIndex, diff, enter_visibility, leave_visibility,
};
use super::player::{Player, flags, update_network_group};
use super::save::send_snapshot;
use super::visibility::VisibilityGrid;
use super::{NetIndex, NetworkDirty, Networkable, PositionDirty, Transform, rpc};
use crate::math::Vec3;
use crate::net::{Outbox, SendInfo, encode};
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

type MovedPlayer = (Entity, &'static Networkable, &'static Transform);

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
        update_network_group(world, e);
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
            world.resource_mut::<Groups>().subscribe(g, conn);
            if let Some(mut s) = world.get_mut::<Subscriber>(e) {
                s.subscribed.push(g);
            }
            enter_visibility(world, e, g);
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

/// port: BasePlayer.EnterGame — once the snapshot queue is empty (EAC is always authenticated
/// on an insecure server): clear ReceivingSnapshot, RPC FinishLoading, RPC ForceViewAnglesTo.
pub fn enter_game(world: &mut World) {
    for e in subscribers_in_order(world) {
        let ready = matches!(
            (world.get::<Player>(e), world.get::<Subscriber>(e)),
            (Some(p), Some(s)) if p.has(flags::RECEIVING_SNAPSHOT) && s.snapshot_queue.is_empty()
        );
        let (Some(conn), Some(id)) = (
            world.get::<Subscriber>(e).map(|s| s.conn),
            world.get::<Networkable>(e).map(|n| n.id),
        ) else {
            continue;
        };
        if !ready {
            continue;
        }
        if let Some(mut p) = world.get_mut::<Player>(e) {
            p.set(flags::RECEIVING_SNAPSHOT, false);
        }
        world.entity_mut(e).insert(NetworkDirty);
        let mut out = world.resource_mut::<Outbox>();
        rpc::client_rpc(&mut out, conn, id, rpc::FINISH_LOADING, Vec::new());
        // Player transforms keep an identity rotation (BasePlayer.cs:15994): forward is +z.
        let forward = rpc::vector_arg(Vec3::new(0.0, 0.0, 1.0));
        rpc::client_rpc(&mut out, conn, id, rpc::FORCE_VIEW_ANGLES_TO, forward);
        tracing::info!("{conn:?} has spawned");
    }
}

/// port: BaseNetworkable.SendNetworkUpdate — the snapshot to every subscriber of its group.
pub fn send_network_updates(world: &mut World) {
    let mut dirty: Vec<(Entity, u64, Option<u32>)> = world
        .query_filtered::<(Entity, &Networkable), With<NetworkDirty>>()
        .iter(world)
        .map(|(e, n)| (e, n.id.0, n.group))
        .collect();
    dirty.sort_by_key(|&(_, id, _)| id);
    for (e, _, group) in dirty {
        world.entity_mut(e).remove::<NetworkDirty>();
        let Some(g) = group else { continue };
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
}

/// port: BasePlayer.SendNetworkPositions — EntityPosition to the group's subscribers (the
/// owner included, as vanilla), ReliableUnordered + Immediate.
pub fn send_network_positions(
    mut commands: Commands,
    moved: Query<MovedPlayer, (With<Player>, With<PositionDirty>)>,
    groups: Res<Groups>,
    time: Res<SimTime>,
    mut outbox: ResMut<Outbox>,
) {
    let mut moved: Vec<_> = moved.iter().collect();
    moved.sort_by_key(|(_, n, _)| n.id);
    for (e, net, tf) in moved {
        commands.entity(e).remove::<PositionDirty>();
        let Some(g) = net.group else { continue };
        let msg = EntityPosition {
            id: net.id.0,
            position: tf.position.proto(),
            rotation: tf.rotation.proto(),
            time: time.seconds(),
            parent: None,
        };
        if let Some(data) = encode(&msg) {
            outbox.broadcast(
                groups.subscribers(g).iter().copied(),
                &data,
                SendInfo::IMMEDIATE_UNORDERED,
            );
        }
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
fn subscribers_in_order(world: &World) -> Vec<Entity> {
    let mut v: Vec<_> = world
        .resource::<SubscriberIndex>()
        .0
        .iter()
        .map(|(&c, &e)| (c, e))
        .collect();
    v.sort_by_key(|&(c, _)| c);
    v.into_iter().map(|(_, e)| e).collect()
}
