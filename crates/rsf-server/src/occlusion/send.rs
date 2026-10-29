//! What the occlusion pass sends: `EntityDestroy` for players lost from sight, snapshots (with
//! their visible children) for players seen for the first time.

use bevy_ecs::prelude::*;
use rsf_net::{DestroyMode, EntityDestroy};

use super::OcclusionState;
use super::pairs::{Info, Pair, Seen};
use crate::entity::save::send_snapshot;
use crate::entity::{Networkable, held};
use crate::net::{ConnId, Outbox, SendInfo};

/// port: BasePlayer.OcclusionSendUpdates — found pairs refresh `lastPlayerVisibility` and,
/// never seen before, get a snapshot; lost pairs that had been seen are forgotten and destroyed.
/// Destroys go first.
pub(super) fn send_updates(world: &mut World, infos: &[Info], found: &[Pair], lost: &[Pair], now: f32) {
    let mut snapshots = Vec::new();
    for &p in found {
        if let Some(mut s) = world.get_mut::<OcclusionState>(infos[p.to].e) {
            s.last_seen.insert(infos[p.from].id, now);
        }
        if p.seen == Seen::None {
            snapshots.push(p);
        }
    }
    for &p in lost.iter().filter(|p| p.seen == Seen::Expired) {
        if let Some(mut s) = world.get_mut::<OcclusionState>(infos[p.to].e) {
            s.last_seen.remove(&infos[p.from].id);
        }
        if let Some(conn) = infos[p.to].conn {
            tracing::debug!("occlusion: player {} hidden from {}", infos[p.from].id, infos[p.to].id);
            destroy_on_client(world, infos[p.from].e, conn);
        }
    }
    for p in snapshots {
        send_snapshot_with_children(world, infos[p.from].e, infos[p.to].e);
    }
}

/// port: BaseEntity.DestroyOnClient — every child first (whether the viewer saw it or not),
/// then the entity, mode 0.
fn destroy_on_client(world: &mut World, e: Entity, conn: ConnId) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else {
        return;
    };
    let children = held::children_of(world, id);
    if !children.is_empty() {
        let ids: Vec<u64> = children.iter().filter_map(|&c| world.get::<Networkable>(c)).map(|n| n.id.0).collect();
        tracing::debug!("occlusion: destroying {} with children {ids:?}", id.0);
    }
    for child in children {
        destroy_on_client(world, child, conn);
    }
    let msg = EntityDestroy {
        id: id.0,
        mode: DestroyMode::NONE,
    };
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &msg, SendInfo::RELIABLE);
}

/// port: BasePlayer.SendEntitySnapshotsWithChildren for one pair — the entity, then each child
/// that `ShouldNetworkTo` the viewer.
fn send_snapshot_with_children(world: &mut World, e: Entity, viewer: Entity) {
    send_snapshot(world, viewer, e);
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else {
        return;
    };
    for child in held::children_of(world, id) {
        send_snapshot(world, viewer, child);
    }
}
