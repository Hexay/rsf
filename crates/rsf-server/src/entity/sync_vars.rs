//! `BaseEntity`'s packed sync var queue. Ours keeps a type's vars in its auto-saved
//! `baseEntity.syncVars` bytes (`WriteAutoSaveSyncVars`, on `Restored`), which the snapshot and
//! the save carry; a changed var goes out as `PackedSyncVar` (`QueueSyncVar` →
//! `SV_PackedSyncVarSendQueue`).

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_net::PackedSyncVar;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::groups::Groups;
use super::save::SaveInfo;
use super::saved::Restored;
use super::Networkable;
use super::stream::Written;
use crate::net::{Outbox, SendInfo};
use crate::probe::{V, inventory};
use crate::vector::FromValue;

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

/// Whether `msg` is of a class with auto-saved vars: only its `AutoSaveSyncVars` override writes `syncVars`.
pub fn auto_saves(msg: &ProtoEntity) -> bool {
    msg.base_entity.as_deref().is_some_and(|b| b.sync_vars.is_some())
}

/// `BaseEntity.Save`'s `AutoSaveSyncVars(info)`; a class with vars writes them in its own part.
pub fn auto_save(info: SaveInfo, msg: &mut ProtoEntity) {
    if !auto_saves(msg) {
        auto_save_sync_vars(info, msg);
    }
}

/// port: BaseNetworkable.AutoSaveSyncVars — no vars: the classes with some override it.
#[crate::probe::hit(host = true)]
pub fn auto_save_sync_vars(_save: SaveInfo, _msg: &mut ProtoEntity) -> bool {
    false
}

/// port: BaseNetworkable.AutoLoadSyncVars — as [`auto_save_sync_vars`].
#[crate::probe::hit]
pub fn auto_load_sync_vars(_world: &World, _e: Entity) -> bool {
    false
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

inventory::submit! {
    crate::watch::Field {
        path: "_serverSyncVarQueue",
        read: |w, e| Some(V::Int(w.get::<Queued>(e).map_or(0, |q| q.mask).into())),
        set: Some(|w, e, v| {
            let mask = u32::from_value(v).ok_or_else(|| format!("not a mask: {v}"))?;
            if mask != 0 {
                w.entity_mut(e).insert(Queued { mask, layout: |_| None });
            } else {
                w.entity_mut(e).remove::<Queued>();
            }
            Ok(())
        }),
    }
}

/// port: BaseEntity.SendPackedSyncVarQueue — the queue's invoke.
#[crate::probe::hit]
pub fn send_packed_sync_var_queue(world: &mut World, e: Entity) {
    send_queue(world, e);
}

/// port: BaseEntity.SV_PackedSyncVarNetStart — the message's header: type, entity id, the queued vars' mask.
#[crate::probe::hit]
fn packed_sync_var_start(world: &World, e: Entity) -> Written {
    let mask = world.get::<Queued>(e).map_or(0, |q| q.mask);
    let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    Written(crate::net::encode(&PackedSyncVar { entity: id, mask, values: Vec::new() }).map(|d| d.to_vec()).unwrap_or_default())
}

/// port: BaseEntity.StopSyncVars — DestroyShared: a queued send never goes out.
#[crate::probe::hit]
pub fn stop_sync_vars(world: &mut World, e: Entity) {
    super::invoke_lockstep::stop_sync_vars(world, e);
}

/// port: OrnateFrame.ShouldInvalidateCache — `FrameText` (1) and `TextColour` (2); `EaselId` is PhotoFrame's.
#[crate::probe::hit]
fn ornate_frame_should_invalidate(_world: &World, _e: Entity, id: u8) -> bool {
    matches!(id, 1 | 2) || id == 0
}

/// port: BaseEntity.SV_PackedSyncVarSendQueue — the queued vars, in id order, to the group;
/// `HandleCache` (every var ported so far `ShouldInvalidateCache`).
#[crate::probe::hit]
pub fn send_queue(world: &mut World, e: Entity) {
    // vanilla returns on `net == null` with the queue kept; a null group throws after clearing it
    let Some(net) = world.get::<Networkable>(e).cloned() else { return };
    if world.get::<Queued>(e).is_none() {
        return;
    }
    let header = packed_sync_var_start(world, e);
    let Some(Queued { mask, layout }) = world.entity_mut(e).take::<Queued>() else { return };
    if crate::deployable::ctx::is(world, e, "OrnateFrame") {
        for id in (0..32).filter(|i| mask & 1 << i != 0) {
            ornate_frame_should_invalidate(world, e, id);
        }
    }
    let Some(b) = values(world, e) else { return };
    let (Some(r), Some(g)) = (layout(&b), net.group) else { return };
    let values: Vec<u8> = (0..r.len()).filter(|&i| mask & 1 << i != 0).flat_map(|i| b[r[i].clone()].to_vec()).collect();
    if let Some(mut log) = world.get_resource_mut::<SentLog>() {
        log.0.push((net.id.0, mask, values.clone()));
    }
    let data = [header.0, values].concat();
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    world.resource_mut::<Outbox>().broadcast(subs, &data.into(), SendInfo::RELIABLE);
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
