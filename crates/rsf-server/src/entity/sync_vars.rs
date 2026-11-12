//! `BaseEntity`'s packed sync var queue. Ours keeps a type's vars in its auto-saved
//! `baseEntity.syncVars` bytes (`WriteAutoSaveSyncVars`, on `Restored`), which the snapshot and
//! the save carry; a changed var goes out as `PackedSyncVar` (`QueueSyncVar` →
//! `SV_PackedSyncVarSendQueue`).

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_net::PackedSyncVar;

use super::groups::Groups;
use super::invoke::{Invoke, due_at, schedule};
use super::saved::Restored;
use super::Networkable;
use crate::net::{Outbox, SendInfo};

/// `WarmupSyncVars`' `Invoke(SendPackedSyncVarQueue, 0.0333f)`.
pub const SEND_DELAY: f32 = 0.0333;

/// Each var's byte range in a type's `syncVars` (weaver id order); `None` when they run short.
pub type Layout = fn(&[u8]) -> Option<Vec<Range<usize>>>;

/// The vars queued for the next `PackedSyncVar` (`_serverSyncVarQueue`).
#[derive(Component, Debug)]
pub struct Queued {
    mask: u32,
    layout: Layout,
}

pub fn bytes(world: &World, e: Entity) -> Option<&[u8]> {
    world.get::<Restored>(e)?.0.base_entity.as_deref()?.sync_vars.as_deref()
}

pub fn bytes_mut(world: &mut World, e: Entity) -> Option<&mut Vec<u8>> {
    world.get_mut::<Restored>(e)?.into_inner().0.base_entity.as_mut()?.sync_vars.as_mut()
}

/// port: BaseEntity.QueueSyncVar + WarmupSyncVars — the send runs 0.0333 s after the first
/// var queued.
#[crate::probe::hit]
pub fn queue(world: &mut World, e: Entity, id: u8, layout: Layout) {
    let mask = world.get::<Queued>(e).map_or(0, |q| q.mask) | 1 << id;
    world.entity_mut(e).insert(Queued { mask, layout });
    if due_at(world, e, Invoke::SendSyncVars).is_none() {
        schedule(world, e, Invoke::SendSyncVars, SEND_DELAY);
    }
}

/// port: BaseEntity.SV_PackedSyncVarSendQueue — the queued vars, in id order, to the group;
/// `HandleCache` (every var ported so far `ShouldInvalidateCache`).
#[crate::probe::hit]
pub fn send_queue(world: &mut World, e: Entity) {
    let Some(Queued { mask, layout }) = world.entity_mut(e).take::<Queued>() else { return };
    let (Some(net), Some(b)) = (world.get::<Networkable>(e).cloned(), bytes(world, e)) else { return };
    let (Some(r), Some(g)) = (layout(b), net.group) else { return };
    let values = (0..r.len()).filter(|&i| mask & 1 << i != 0).flat_map(|i| b[r[i].clone()].to_vec()).collect();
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
    let (Some(net), Some(b)) = (world.get::<Networkable>(e).cloned(), bytes(world, e)) else { return };
    let (Some(r), Some(g)) = (layout(b), net.group) else { return };
    let Some(value) = r.get(id as usize).map(|r| b[r.clone()].to_vec()) else { return };
    let msg = rsf_net::SyncVar { entity: net.id.0, var: id, value };
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    if let Some(data) = crate::net::encode(&msg) {
        world.resource_mut::<Outbox>().broadcast(subs, &data, SendInfo::RELIABLE);
    }
    super::net_cache::invalidate(world, e);
}
