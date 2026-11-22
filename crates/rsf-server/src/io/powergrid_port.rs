//! `PowergridManager`'s weaver sync var `CurrentStage` (id 0, i32 LE in the restored record's
//! `syncVars`), its sorted entity list and fuse-order restore, and `PowergridStageChangeWorkQueue`'s
//! state (PowergridManager.cs:63-200, 357-405, 579-690; PowergridStageChangeWorkQueue.cs).
//! Breadth pass: unwired; `io::{grid, grid_queue}` hold the live paths.

use std::collections::HashSet;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::entity::sync_vars;

const CURRENT_STAGE: u8 = 0;

/// port: PowergridManager.__GetWeaverID
#[crate::probe::hit]
pub fn weaver_id(name: &str) -> u8 {
    if name == "CurrentStage" { CURRENT_STAGE } else { u8::MAX }
}

fn layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

/// port: PowergridManager.get_CurrentStage
#[crate::probe::hit]
pub fn current_stage(world: &World, e: Entity) -> i32 {
    sync_vars::bytes(world, e)
        .and_then(|b| b.get(0..4))
        .map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// port: PowergridManager.set_CurrentStage — a change is stored and `QueueSyncVar(0)`.
#[crate::probe::hit]
pub fn set_current_stage(world: &mut World, e: Entity, v: i32) {
    let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(e) else { return };
    let Some(base) = rec.0.base_entity.as_deref_mut() else { return };
    let b = base.sync_vars.get_or_insert_with(|| vec![0; 4]);
    if b.len() < 4 {
        b.resize(4, 0);
    }
    if i32::from_le_bytes([b[0], b[1], b[2], b[3]]) == v {
        return;
    }
    b[0..4].copy_from_slice(&v.to_le_bytes());
    sync_vars::queue(world, e, CURRENT_STAGE, layout);
}

/// port: PowergridManager.WriteSyncVar — id 0 only.
#[crate::probe::hit]
pub fn write_sync_var(world: &World, e: Entity, id: u8, out: &mut Vec<u8>) -> bool {
    if id == CURRENT_STAGE {
        out.extend_from_slice(&current_stage(world, e).to_le_bytes());
        return true;
    }
    false
}

/// port: PowergridManager.OnSyncVar — the raw field write; a short read is logged, var kept.
#[crate::probe::hit]
pub fn on_sync_var(world: &mut World, e: Entity, id: u8, reader: &mut &[u8]) -> bool {
    if id != CURRENT_STAGE {
        return false;
    }
    let Some((v, rest)) = reader.split_first_chunk::<4>() else {
        tracing::error!("PowergridManager.OnSyncVar: read past end");
        return true;
    };
    let v = *v;
    *reader = rest;
    if let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 4) {
        b[0..4].copy_from_slice(&v);
    }
    true
}

/// port: PowergridManager.WriteAutoSaveSyncVars
#[crate::probe::hit]
pub fn write_auto_save_sync_vars(world: &World, e: Entity, out: &mut Vec<u8>) {
    write_sync_var(world, e, CURRENT_STAGE, out);
}

/// port: PowergridManager.ReadAutoSaveSyncVars
#[crate::probe::hit]
pub fn read_auto_save_sync_vars(world: &mut World, e: Entity, mut reader: &[u8]) {
    on_sync_var(world, e, CURRENT_STAGE, &mut reader);
}

/// port: PowergridManager.AutoSaveSyncVars — `_autosaveBuffer` (grown, never shrunk) becomes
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

/// port: PowergridManager.AutoLoadSyncVars
#[crate::probe::hit]
pub fn auto_load_sync_vars(world: &mut World, e: Entity, msg: &ProtoEntity) -> bool {
    if let Some(v) = msg.base_entity.as_deref().and_then(|b| b.sync_vars.clone()) {
        read_auto_save_sync_vars(world, e, &v);
    }
    true
}

/// port: PowergridManager.FindSortedInsertIndex — after every entry at or below `sqr_distance`
/// (`sorted` = the list's `SqrDistanceToPowerPlant`s).
#[crate::probe::hit]
pub fn find_sorted_insert_index(sorted: &[f32], sqr_distance: f32) -> usize {
    let (mut num, mut num2) = (0usize, sorted.len());
    while num < num2 {
        let num3 = (num + num2) >> 1;
        if sorted[num3] <= sqr_distance {
            num = num3 + 1;
        } else {
            num2 = num3;
        }
    }
    num
}

/// port: PowergridManager.Load — disk: `fuseItemIds` appended to the loaded order.
#[crate::probe::hit]
pub fn load(loaded_order: &mut Option<Vec<u64>>, from_disk: bool, fuse_item_ids: Option<&[u64]>) {
    if from_disk && let Some(ids) = fuse_item_ids {
        loaded_order.get_or_insert_with(Vec::new).extend_from_slice(ids);
    }
}

/// port: PowergridManager.Server_RestoreFuseInsertionOrder — the inserted fuses (by uid) in the
/// loaded order first, the rest after in their order; the loaded order is dropped.
#[crate::probe::hit]
pub fn restore_fuse_insertion_order(inserted: &mut Vec<u64>, loaded_order: &mut Option<Vec<u64>>) {
    let Some(order) = loaded_order.as_ref().filter(|o| !o.is_empty()) else { return };
    let mut pooled = Vec::with_capacity(inserted.len());
    for id in order {
        if let Some(j) = inserted.iter().position(|f| f == id) {
            pooled.push(inserted.remove(j));
        }
    }
    pooled.append(inserted);
    *inserted = pooled;
    *loaded_order = None;
}

/// `PowergridStageChangeWorkQueue`'s state over the manager's sorted entity list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StageChangeWorkQueue {
    pub current_index: usize,
    pub is_running: bool,
    pub last_update_time: f64,
    pub cooldown_timer: f64,
    pub skip_entities: HashSet<Entity>,
}

impl StageChangeWorkQueue {
    /// port: PowergridStageChangeWorkQueue.get_ListLength
    #[crate::probe::hit]
    pub fn list_length(entities: Option<&[Entity]>) -> usize {
        entities.map_or(0, <[Entity]>::len)
    }

    /// port: PowergridStageChangeWorkQueue.get_powergridEntities — the manager's list itself.
    #[crate::probe::hit]
    pub fn powergrid_entities(list: &[Entity]) -> &[Entity] {
        list
    }

    /// port: PowergridStageChangeWorkQueue.StopWorkQueue
    #[crate::probe::hit]
    pub fn stop(&mut self) {
        self.current_index = 0;
        self.is_running = false;
        self.skip_entities.clear();
    }

    /// port: PowergridStageChangeWorkQueue.StartWorkQueue — `now` = `Time.timeAsDouble`.
    #[crate::probe::hit]
    pub fn start(&mut self, now: f64) {
        self.is_running = true;
        self.last_update_time = now;
    }

    /// port: PowergridStageChangeWorkQueue.RestartWorkQueue
    #[crate::probe::hit]
    pub fn restart(&mut self, now: f64) {
        self.stop();
        self.start(now);
    }

    /// port: PowergridStageChangeWorkQueue.OnEntityInserted — a running pass skips the newcomer
    /// (it was told the stage on insert) and keeps its place.
    #[crate::probe::hit]
    pub fn on_entity_inserted(&mut self, index: usize, entity: Entity) {
        if self.is_running {
            self.skip_entities.insert(entity);
            if index < self.current_index {
                self.current_index += 1;
            }
        }
    }

    /// port: PowergridStageChangeWorkQueue.OnEntityRemoved
    #[crate::probe::hit]
    pub fn on_entity_removed(&mut self, index: usize, entity: Entity) {
        if self.is_running {
            self.skip_entities.remove(&entity);
            if index < self.current_index {
                self.current_index -= 1;
            }
        }
    }
}
