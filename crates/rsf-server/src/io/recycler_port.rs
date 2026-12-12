//! `Recycler`'s weaver sync vars (0 `CurrentReceivedPowergridStage`, 1 `RecyclerTypeSyncVar`,
//! both auto-saved), type and safe-zone helpers (Recycler.cs:77-114, 162-165, 485-544, 590-598,
//! 623-779). Vars live in the restored record's `syncVars` bytes (`grid_queue::recycler_var`).
//! Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::grid_queue::{recycler_layout, recycler_refresh, recycler_var, set_flag_sent};
use crate::base::flags::{RESERVED9, RESERVED11};
use crate::deployable::ctx;
use crate::entity::sync_vars;

/// `RecyclerConfig.RecyclerType.Green` / `Yellow`.
pub const GREEN: i32 = 0;
pub const YELLOW: i32 = 1;

/// port: Recycler.__GetWeaverID
#[crate::probe::hit]
pub fn weaver_id(name: &str) -> u8 {
    match name {
        "CurrentReceivedPowergridStage" => 0,
        "RecyclerTypeSyncVar" => 1,
        _ => u8::MAX,
    }
}

/// port: Recycler.get_RecyclerTypeSyncVar
#[crate::probe::hit]
pub fn recycler_type_sync_var(world: &World, e: Entity) -> i32 {
    recycler_var(world, e, 1)
}

/// port: Recycler.set_CurrentReceivedPowergridStage — changed: write, `QueueSyncVar(0)`.
#[crate::probe::hit]
pub fn set_current_received_powergrid_stage(world: &mut World, e: Entity, value: i32) {
    set_var(world, e, 0, value);
}

/// port: Recycler.set_RecyclerTypeSyncVar
#[crate::probe::hit]
pub fn set_recycler_type_sync_var(world: &mut World, e: Entity, value: i32) {
    set_var(world, e, 1, value);
}

fn set_var(world: &mut World, e: Entity, id: u8, value: i32) {
    let at = usize::from(id) * 4;
    let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= at + 4) else { return };
    if b[at..at + 4] == value.to_le_bytes() {
        return;
    }
    b[at..at + 4].copy_from_slice(&value.to_le_bytes());
    sync_vars::queue(world, e, id, recycler_layout);
}

/// port: Recycler.WriteSyncVar — false for an id it doesn't own (`BaseEntity`'s: none).
#[crate::probe::hit]
pub fn write_sync_var(world: &World, e: Entity, id: u8, out: &mut Vec<u8>) -> bool {
    if id > 1 {
        return false;
    }
    out.extend_from_slice(&recycler_var(world, e, usize::from(id)).to_le_bytes());
    true
}

/// port: Recycler.OnSyncVar — the raw field write; a short read throws and is logged.
#[crate::probe::hit]
pub fn on_sync_var(world: &mut World, e: Entity, id: u8, reader: &mut &[u8], _from_auto_save: bool) -> bool {
    if id > 1 {
        return false;
    }
    let Some((v, rest)) = reader.split_first_chunk::<4>() else {
        tracing::error!("Recycler.OnSyncVar: read past end");
        return true;
    };
    let v = *v;
    *reader = rest;
    let at = usize::from(id) * 4;
    if let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= at + 4) {
        b[at..at + 4].copy_from_slice(&v);
    }
    if id == 1 {
        on_sync_var_recycler_type_sync_var();
    }
    true
}

/// port: Recycler.OnSyncVar_RecyclerTypeSyncVar — empty on the server.
#[crate::probe::hit]
pub fn on_sync_var_recycler_type_sync_var() {}

/// port: Recycler.WriteAutoSaveSyncVars — ids 0, 1.
#[crate::probe::hit]
pub fn write_auto_save_sync_vars(world: &World, e: Entity, out: &mut Vec<u8>) {
    write_sync_var(world, e, 0, out);
    write_sync_var(world, e, 1, out);
}

/// port: Recycler.ReadAutoSaveSyncVars
#[crate::probe::hit]
pub fn read_auto_save_sync_vars(world: &mut World, e: Entity, mut reader: &[u8]) {
    on_sync_var(world, e, 0, &mut reader, true);
    on_sync_var(world, e, 1, &mut reader, true);
}

/// port: Recycler.AutoSaveSyncVars — `_autosaveBuffer` (grown, never shrunk) becomes
/// `baseEntity.syncVars` whole.
#[crate::probe::hit]
pub fn auto_save_sync_vars(world: &World, e: Entity, buffer: &mut Vec<u8>, msg: &mut ProtoEntity) -> bool {
    let mut w = Vec::new();
    write_auto_save_sync_vars(world, e, &mut w);
    if buffer.len() < w.len() {
        *buffer = vec![0; w.len()];
    }
    buffer[..w.len()].copy_from_slice(&w);
    if let Some(b) = msg.base_entity.as_deref_mut() {
        b.sync_vars = Some(buffer.clone());
    }
    true
}

/// port: Recycler.AutoLoadSyncVars
#[crate::probe::hit]
pub fn auto_load_sync_vars(world: &mut World, e: Entity, msg: &ProtoEntity) -> bool {
    if let Some(v) = msg.base_entity.as_deref().and_then(|b| b.sync_vars.clone()) {
        read_auto_save_sync_vars(world, e, &v);
    }
    true
}

/// port: Recycler.ResetSyncVars — both 0 (after base).
#[crate::probe::hit]
pub fn reset_sync_vars(world: &mut World, e: Entity) {
    crate::emit::live::hooks::reset_sync_vars(world, e);
    if let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 8) {
        b[..8].fill(0);
    }
}

/// port: Recycler.ShouldInvalidateCache — both vars do. TODO(exact): base ids.
#[crate::probe::hit]
pub fn should_invalidate_cache(id: u8) -> bool {
    id <= 1
}

/// port: Recycler.ResetState — `base.ResetState()` only.
#[crate::probe::hit]
pub fn reset_state() {}

/// port: Recycler.IsSafezoneRecycler — `Reserved9`.
#[crate::probe::hit]
pub fn is_safezone_recycler(world: &World, e: Entity) -> bool {
    ctx::has(world, e, RESERVED9)
}

/// port: Recycler.GetRecyclerType — a Yellow outside a safe zone is Green.
#[crate::probe::hit]
pub fn get_recycler_type(world: &World, e: Entity) -> i32 {
    let t = recycler_type_sync_var(world, e);
    if !is_safezone_recycler(world, e) && t == YELLOW { GREEN } else { t }
}

/// port: Recycler.OnFlagsChanged — after base: losing `Reserved11` (powergrid) stops recycling.
#[crate::probe::hit]
pub fn on_flags_changed(old: i32, next: i32) -> bool {
    let (was, is) = (old & RESERVED11 == RESERVED11, next & RESERVED11 == RESERVED11);
    was != is && !is
}

/// A trigger `IsInSafeZone`'s 1 m overlap (layer 262144, triggers) found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafeTrigger {
    SafeZone,
    /// `TriggerSafeZoneOverride` and its `IsCombatActive`.
    Override { combat_active: bool },
    Other,
}

/// port: Recycler.IsInSafeZone — an active game mode without `safeZone` says no; else any
/// TriggerSafeZone, unless a combat-active override comes first-after (it ends the scan).
#[crate::probe::hit]
pub fn is_in_safe_zone(game_mode_safe_zone: Option<bool>, triggers: &[SafeTrigger]) -> bool {
    if game_mode_safe_zone == Some(false) {
        return false;
    }
    let mut result = false;
    for t in triggers {
        match t {
            SafeTrigger::SafeZone => result = true,
            SafeTrigger::Override { combat_active: true } => return false,
            _ => {}
        }
    }
    result
}

/// port: Recycler.UpdateInSafeZone — `Reserved9` = in a safe zone (flags update), then the
/// powergrid refresh.
#[crate::probe::hit]
pub fn update_in_safe_zone(world: &mut World, e: Entity, in_safe_zone: bool) {
    set_flag_sent(world, e, RESERVED9, in_safe_zone);
    recycler_refresh(world, e);
}
