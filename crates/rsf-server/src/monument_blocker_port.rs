//! `MonumentBlocker`'s weaver sync-var family (`HealthSync`, id 0, f32 LE in the restored
//! record's `syncVars`), save/load of the grace timer and small members (MonumentBlocker.cs).
//! Breadth pass: unwired; `monument_blocker` holds the live ServerInit.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::entity::sync_vars;

const HEALTH_SYNC: u8 = 0;

/// `gracePeriodTimer` (seconds of decay grace used up).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct BlockerGrace(pub f32);

/// port: MonumentBlocker.__GetWeaverID
#[crate::probe::hit]
pub fn weaver_id(name: &str) -> u8 {
    if name == "HealthSync" { HEALTH_SYNC } else { u8::MAX }
}

fn layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

fn health_sync(world: &World, e: Entity) -> f32 {
    sync_vars::bytes(world, e)
        .and_then(|b| b.get(0..4))
        .map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// port: MonumentBlocker.set_HealthSync — unchanged (`IsSyncVarEqual`, NaN equals NaN) or stored
/// and `QueueSyncVar(0)`. Same as `monument_blocker`'s private setter.
#[crate::probe::hit]
pub fn set_health_sync(world: &mut World, e: Entity, v: f32) {
    let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(e) else { return };
    let Some(base) = rec.0.base_entity.as_deref_mut() else { return };
    let b = base.sync_vars.get_or_insert_with(|| vec![0; 4]);
    if b.len() < 4 {
        b.resize(4, 0);
    }
    let old = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    if old == v || (old.is_nan() && v.is_nan()) {
        return;
    }
    b[0..4].copy_from_slice(&v.to_le_bytes());
    sync_vars::queue(world, e, HEALTH_SYNC, layout);
}

/// port: MonumentBlocker.WriteSyncVar — id 0 only (`BaseEntity` owns none). The
/// `developer > 2` log line is not written.
#[crate::probe::hit]
pub fn write_sync_var(world: &World, e: Entity, id: u8, out: &mut Vec<u8>) -> bool {
    if id == HEALTH_SYNC {
        out.extend_from_slice(&health_sync(world, e).to_le_bytes());
        return true;
    }
    false
}

/// port: MonumentBlocker.OnSyncVar — the raw field write; a short read is logged, var kept.
#[crate::probe::hit]
pub fn on_sync_var(world: &mut World, e: Entity, id: u8, reader: &mut &[u8]) -> bool {
    if id != HEALTH_SYNC {
        return false;
    }
    let Some((v, rest)) = reader.split_first_chunk::<4>() else {
        tracing::error!("MonumentBlocker.OnSyncVar: read past end");
        return true;
    };
    let v = *v;
    *reader = rest;
    if let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 4) {
        b[0..4].copy_from_slice(&v);
    }
    true
}

/// port: MonumentBlocker.WriteAutoSaveSyncVars
#[crate::probe::hit]
pub fn write_auto_save_sync_vars(world: &World, e: Entity, out: &mut Vec<u8>) {
    write_sync_var(world, e, HEALTH_SYNC, out);
}

/// port: MonumentBlocker.ReadAutoSaveSyncVars
#[crate::probe::hit]
pub fn read_auto_save_sync_vars(world: &mut World, e: Entity, mut reader: &[u8]) {
    on_sync_var(world, e, HEALTH_SYNC, &mut reader);
}

/// port: MonumentBlocker.AutoSaveSyncVars — `_autosaveBuffer` (grown, never shrunk) becomes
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

/// port: MonumentBlocker.AutoLoadSyncVars
#[crate::probe::hit]
pub fn auto_load_sync_vars(world: &mut World, e: Entity, msg: &ProtoEntity) -> bool {
    if let Some(v) = msg.base_entity.as_deref().and_then(|b| b.sync_vars.clone()) {
        read_auto_save_sync_vars(world, e, &v);
    }
    true
}

/// port: MonumentBlocker.ShouldInvalidateCache — `HealthSync` does. TODO(exact): base ids.
#[crate::probe::hit]
pub fn should_invalidate_cache(id: u8) -> bool {
    id == HEALTH_SYNC
}

/// port: MonumentBlocker.OnHealthChanged — the staged `UpdateNetworkStage` invoke (caller) and
/// `HealthSync = health`.
#[crate::probe::hit]
pub fn on_health_changed(world: &mut World, e: Entity) {
    crate::gather::stage::on_health_changed(world, e);
    let health = world.get::<crate::gather::resource::Resource>(e).map_or(0.0, |r| r.health);
    set_health_sync(world, e, health);
}

/// port: MonumentBlocker.RebuildNavigation — whether the navmesh tiles under its bounds rebuild
/// (custom navigation present, Unity's navmesh unused).
#[crate::probe::hit]
pub fn rebuild_navigation(use_unity_navmesh: bool, has_rust_navigation: bool) -> bool {
    !use_unity_navmesh && has_rust_navigation
}

/// port: MonumentBlocker.UpdateNetworkStage — after the base update, a new stage on a live
/// blocker sends `Client_SpawnGibStage(stage)`; returns the stage to send.
#[crate::probe::hit]
pub fn update_network_stage_gib(old_stage: i32, new_stage: i32, health: f32) -> Option<i32> {
    (new_stage != old_stage && health.partial_cmp(&0.0).is_none_or(std::cmp::Ordering::is_gt)).then_some(new_stage)
}

/// port: MonumentBlocker.Save — disk: `monumentBlocker.gracePeriodTimer`.
#[crate::probe::hit]
pub fn save(grace: BlockerGrace, for_disk: bool) -> Option<f32> {
    for_disk.then_some(grace.0)
}

/// What `MonumentBlocker.Load` from disk sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockerLoad {
    pub grace: Option<f32>,
    /// `health = HealthSync = resource.health`, then `UpdateNetworkStage`.
    pub health: Option<f32>,
}

/// port: MonumentBlocker.Load — disk only.
#[crate::probe::hit]
pub fn load(from_disk: bool, saved_grace: Option<f32>, saved_health: Option<f32>) -> BlockerLoad {
    if !from_disk {
        return BlockerLoad { grace: None, health: None };
    }
    BlockerLoad { grace: saved_grace, health: saved_health }
}

/// port: MonumentBlocker.AddGracePeriodTime — never below 0.
#[crate::probe::hit]
pub fn add_grace_period_time(grace: &mut BlockerGrace, seconds: f32) {
    grace.0 = (grace.0 + seconds).max(0.0);
}
