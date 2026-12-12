//! `BaseEntity`'s packed sync var queue. Ours keeps a type's vars in its auto-saved
//! `baseEntity.syncVars` bytes (`WriteAutoSaveSyncVars`, on `Restored`), which the snapshot and
//! the save carry; a changed var goes out as `PackedSyncVar` (`QueueSyncVar` →
//! `SV_PackedSyncVarSendQueue`).

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_net::PackedSyncVar;

use super::groups::Groups;
use super::saved::Restored;
use super::Networkable;
use crate::net::{Outbox, SendInfo};

/// `WarmupSyncVars`' `Invoke(SendPackedSyncVarQueue, 0.0333f)`.
pub const SEND_DELAY: f32 = 0.0333;

/// Each var's byte range in a type's `syncVars` (weaver id order); `None` when they run short.
pub type Layout = fn(&[u8]) -> Option<Vec<Range<usize>>>;

/// Test record of every `PackedSyncVar` sent: (net id, mask, values); only tests insert it.
#[derive(Resource, Debug, Default)]
pub struct SentLog(pub Vec<(u64, u32, Vec<u8>)>);

/// The vars queued for the next `PackedSyncVar` (`_serverSyncVarQueue`).
#[derive(Component, Debug)]
pub struct Queued {
    mask: u32,
    layout: Layout,
}

/// A type's network-only vars (not in `WriteAutoSaveSyncVars`), after the auto-saved ones in a
/// [`Layout`]'s bytes.
#[derive(Component, Debug, Clone, Default)]
pub struct NetOnly(pub Vec<u8>);

pub fn bytes(world: &World, e: Entity) -> Option<&[u8]> {
    world.get::<Restored>(e)?.0.base_entity.as_deref()?.sync_vars.as_deref()
}

/// The auto-saved bytes then [`NetOnly`]'s; `None` when the entity has neither.
fn values(world: &World, e: Entity) -> Option<Vec<u8>> {
    let (saved, net) = (bytes(world, e), world.get::<NetOnly>(e));
    if saved.is_none() && net.is_none() {
        return None;
    }
    Some([saved.unwrap_or_default(), net.map_or(&[][..], |n| &n.0)].concat())
}

pub fn bytes_mut(world: &mut World, e: Entity) -> Option<&mut Vec<u8>> {
    world.get_mut::<Restored>(e)?.into_inner().0.base_entity.as_mut()?.sync_vars.as_mut()
}

/// port: BaseEntity.QueueSyncVar — the send runs 0.0333 s after the first
/// var queued.
/// port: BaseEntity.WarmupSyncVars
#[crate::probe::hit]
pub fn queue(world: &mut World, e: Entity, id: u8, layout: Layout) {
    let mask = world.get::<Queued>(e).map_or(0, |q| q.mask) | 1 << id;
    world.entity_mut(e).insert(Queued { mask, layout });
    super::invoke_lockstep::send_sync_vars(world, e);
}

/// port: BaseEntity.SV_PackedSyncVarSendQueue — the queued vars, in id order, to the group;
/// `HandleCache` (every var ported so far `ShouldInvalidateCache`).
#[crate::probe::hit]
pub fn send_queue(world: &mut World, e: Entity) {
    // vanilla returns on `net == null` with the queue kept; a null group throws after clearing it
    let Some(net) = world.get::<Networkable>(e).cloned() else { return };
    let Some(Queued { mask, layout }) = world.entity_mut(e).take::<Queued>() else { return };
    let Some(b) = values(world, e) else { return };
    let (Some(r), Some(g)) = (layout(&b), net.group) else { return };
    let values: Vec<u8> = (0..r.len()).filter(|&i| mask & 1 << i != 0).flat_map(|i| b[r[i].clone()].to_vec()).collect();
    if let Some(mut log) = world.get_resource_mut::<SentLog>() {
        log.0.push((net.id.0, mask, values.clone()));
    }
    let msg = PackedSyncVar { entity: net.id.0, mask, values };
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    if let Some(data) = crate::net::encode(&msg) {
        world.resource_mut::<Outbox>().broadcast(subs, &data, SendInfo::RELIABLE);
    }
    super::net_cache::invalidate(world, e);
}

/// port: BaseEntity.SV_SyncVarSend — var `id` alone, now, as `SyncVar`; `HandleCache` as above.
#[crate::probe::hit]
pub fn send_now(world: &mut World, e: Entity, id: u8, layout: Layout) {
    let Some(b) = values(world, e) else { return };
    let Some(value) = layout(&b).and_then(|r| r.get(id as usize).map(|r| b[r.clone()].to_vec())) else { return };
    send_value(world, e, id, value);
}

/// [`send_now`] of a var ours does not keep in the bytes (`value` = its `WriteSyncVar` bytes).
pub fn send_value(world: &mut World, e: Entity, id: u8, value: Vec<u8>) {
    let Some(net) = world.get::<Networkable>(e).cloned() else { return };
    let Some(g) = net.group else { return };
    let msg = rsf_net::SyncVar { entity: net.id.0, var: id, value };
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    if let Some(data) = crate::net::encode(&msg) {
        world.resource_mut::<Outbox>().broadcast(subs, &data, SendInfo::RELIABLE);
    }
    super::net_cache::invalidate(world, e);
}
