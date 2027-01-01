//! What the occlusion pass sends: `EntityDestroy` for players lost from sight, snapshots (with
//! their visible children) for players seen for the first time.

use bevy_ecs::prelude::*;
use rsf_net::{DestroyMode, EntityDestroy};

use super::OcclusionState;
use super::pairs::{Info, Pair, Seen};
use crate::entity::save::{send_snapshot, should_network_to};
use crate::entity::{Networkable, held_children};
use crate::net::{ConnId, Outbox, SendInfo};

/// port: BasePlayer.OcclusionSendUpdates — found pairs refresh `lastPlayerVisibility` and,
/// never seen before, get a snapshot; lost pairs that had been seen are forgotten and destroyed.
/// Destroys go first.
#[crate::probe::hit]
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
/// then the entity, mode 0; never a player to its own connection.
#[crate::probe::hit]
pub(crate) fn destroy_on_client(world: &mut World, e: Entity, conn: ConnId) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else {
        return;
    };
    for child in held_children::all(world, e) {
        destroy_on_client(world, child, conn);
    }
    if crate::deployable::ctx::conn(world, e) == Some(conn) {
        tracing::error!("Attempted to send EntityDestroy to connection's local player, this would cause chaos on the client. Skipping message");
        return;
    }
    let msg = EntityDestroy {
        id: id.0,
        mode: DestroyMode::NONE,
    };
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &msg, SendInfo::RELIABLE);
    crate::entity::rust_log::log_entry(world, e, crate::entity::rust_log::EntryType::Network, 2, &|| "EntityDestroy".into());
}

/// port: BasePlayer.SendEntitySnapshotsWithChildren for one pair — the entity, then each child
/// that `ShouldNetworkTo` the viewer, with its own.
#[crate::probe::hit]
fn send_snapshot_with_children(world: &mut World, e: Entity, viewer: Entity) {
    send_snapshot(world, viewer, e);
    for child in held_children::all(world, e) {
        if should_network_to(world, child, viewer) {
            send_snapshot_with_children(world, child, viewer);
        }
    }
}
