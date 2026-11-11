//! `LivestockAnimal`'s sync vars (weaver ids 0–6: IsMale, PregnantPartner, AnimalName,
//! LeadingPlayer, HomeTc, Genes, PregnantPartnerGenes). Ours keeps them in the auto-saved
//! `baseEntity.syncVars` bytes (`WriteAutoSaveSyncVars`), which the snapshot and the save carry;
//! a change goes out as `PackedSyncVar` (`QueueSyncVar` → `SV_PackedSyncVarSendQueue`).

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_net::PackedSyncVar;

use super::Timer;
use crate::entity::groups::Groups;
use crate::entity::invoke::{Invoke, due_at, schedule};
use crate::entity::saved::Restored;
use crate::entity::Networkable;
use crate::net::{Outbox, SendInfo};

pub const LEADING_PLAYER: u8 = 3;
/// `WarmupSyncVars`' `Invoke(SendPackedSyncVarQueue, 0.0333f)`.
const SEND_DELAY: f32 = 0.0333;

/// The auto-saved vars the server reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncVars {
    pub is_male: bool,
    pub leading: u64,
    pub home_tc: u64,
    pub genes: i32,
}

/// Each var's byte range (`SyncVarNetWrite`: bool 1, EntityRef 8, string u32 length + UTF-8,
/// int 4); `None` when the bytes run short.
fn ranges(b: &[u8]) -> Option<[Range<usize>; 7]> {
    let name = u32::from_le_bytes(b.get(9..13)?.try_into().ok()?) as usize;
    let lens = [1, 8, 4 + name, 8, 8, 4, 4];
    let mut out: [Range<usize>; 7] = Default::default();
    let mut at = 0;
    for (r, n) in out.iter_mut().zip(lens) {
        *r = at..at + n;
        at += n;
    }
    (b.len() >= at).then_some(out)
}

fn u64_at(b: &[u8], r: &Range<usize>) -> u64 {
    b.get(r.start..r.start + 8).and_then(|s| s.try_into().ok()).map_or(0, u64::from_le_bytes)
}

/// `NetRead` of the auto-saved vars; `None` when the bytes run short.
pub fn sync_vars(b: &[u8]) -> Option<SyncVars> {
    let r = ranges(b)?;
    let genes = b.get(r[5].clone()).and_then(|s| s.try_into().ok()).map_or(0, i32::from_le_bytes);
    Some(SyncVars { is_male: b[0] != 0, leading: u64_at(b, &r[3]), home_tc: u64_at(b, &r[4]), genes })
}

fn bytes(world: &World, e: Entity) -> Option<&[u8]> {
    world.get::<Restored>(e)?.0.base_entity.as_deref()?.sync_vars.as_deref()
}

pub fn of(world: &World, e: Entity) -> SyncVars {
    bytes(world, e).and_then(sync_vars).unwrap_or_default()
}

/// port: LivestockAnimal.LeadingPlayer's setter — a changed value queues the var.
#[crate::probe::hit]
pub fn set_leading(world: &mut World, e: Entity, uid: u64) {
    if write_leading(world, e, uid) {
        queue(world, e, LEADING_PLAYER);
    }
}

/// `LeadingPlayer` written into the bytes; `true` when it changed.
pub fn write_leading(world: &mut World, e: Entity, uid: u64) -> bool {
    let Some(mut r) = world.get_mut::<Restored>(e) else { return false };
    let Some(b) = r.0.base_entity.as_mut().and_then(|b| b.sync_vars.as_mut()) else { return false };
    let Some(range) = ranges(b).map(|r| r[LEADING_PLAYER as usize].clone()) else { return false };
    if u64_at(b, &range) == uid {
        return false;
    }
    b[range].copy_from_slice(&uid.to_le_bytes());
    true
}

/// The vars queued for the next `PackedSyncVar` (`_serverSyncVarQueue`).
#[derive(Component, Debug, Default)]
pub struct Queued(u32);

/// port: BaseEntity.QueueSyncVar + WarmupSyncVars — the send runs 0.0333 s after the first
/// var queued.
#[crate::probe::hit]
fn queue(world: &mut World, e: Entity, id: u8) {
    let mask = world.get::<Queued>(e).map_or(0, |q| q.0) | 1 << id;
    world.entity_mut(e).insert(Queued(mask));
    let timer = Invoke::Livestock(Timer::SendSyncVars);
    if due_at(world, e, timer).is_none() {
        schedule(world, e, timer, SEND_DELAY);
    }
}

/// port: BaseEntity.SV_PackedSyncVarSendQueue — the queued vars, in id order, to the group;
/// `HandleCache` (every livestock var `ShouldInvalidateCache`).
#[crate::probe::hit]
pub fn send_queue(world: &mut World, e: Entity) {
    let Some(Queued(mask)) = world.entity_mut(e).take::<Queued>() else { return };
    let (Some(net), Some(b)) = (world.get::<Networkable>(e).cloned(), bytes(world, e)) else { return };
    let (Some(r), Some(g)) = (ranges(b), net.group) else { return };
    let values = (0..7).filter(|i| mask & 1 << i != 0).flat_map(|i| b[r[i].clone()].to_vec()).collect();
    let msg = PackedSyncVar { entity: net.id.0, mask, values };
    let subs = world.resource::<Groups>().subscribers(g).to_vec();
    if let Some(data) = crate::net::encode(&msg) {
        world.resource_mut::<Outbox>().broadcast(subs, &data, SendInfo::RELIABLE);
    }
    crate::entity::net_cache::invalidate(world, e);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn a_calfs_sync_vars_give_its_genes() {
        // hunt-10 s7 calfmale 33309's syncVars ("Sherman").
        let b = hex("01000000000000000007000000536865726d616e0000000000000000000000000000000059d61a0400000000");
        let v = sync_vars(&b).unwrap();
        assert_eq!(v, SyncVars { is_male: true, leading: 0, home_tc: 0, genes: 0x041A_D659 });
        assert_eq!(ranges(&b).unwrap()[LEADING_PLAYER as usize], 20..28);
    }
}
