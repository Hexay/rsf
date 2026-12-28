//! `ChickenCoop`'s work queue, init and save (ChickenCoop.cs:13-34, 152-201, 281-330). Live coop
//! code is `deployable::farm::coop`, which uses the status and save; the rest is unwired.

use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{ChickenCoop as ProtoChickenCoop, ChickenStatus};

/// `ChickenCoop.AnimalStatus`: the hatched chicken's uid (0 = unset) and `TimeUntilHatch`'s target `Time.time`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AnimalStatus {
    pub spawned_animal: u64,
    pub time_until_hatch: f32,
}

/// port: ChickenCoop+AnimalStatus.CopyTo — `time` = the save's `cachedTime.Time`.
#[crate::probe::hit]
pub fn animal_status_copy_to(a: &AnimalStatus, time: f32) -> ChickenStatus {
    ChickenStatus { spawned_chicken: NetworkableId(a.spawned_animal), time_until_hatch: a.time_until_hatch - time }
}

/// port: ChickenCoop+AnimalStatus.CopyFrom — `TimeUntil` from the stored seconds left at `now`.
#[crate::probe::hit]
pub fn animal_status_copy_from(s: &ChickenStatus, now: f32) -> AnimalStatus {
    AnimalStatus { spawned_animal: s.spawned_chicken.0, time_until_hatch: now + s.time_until_hatch }
}

/// port: ChickenCoop.Save
#[crate::probe::hit]
pub fn save(animals: &[AnimalStatus], cached_time: f32) -> ProtoChickenCoop {
    ProtoChickenCoop { chickens: animals.iter().map(|a| animal_status_copy_to(a, cached_time)).collect() }
}

/// What `ChickenCoop.ServerInit` does after `StorageContainer.ServerInit`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoopInit {
    /// `InvokeRepeating(ScheduleWorkQueue, Random.Range(0, SunCheckRate), SunCheckRate)`.
    pub schedule_delay: f32,
    pub schedule_repeat: f32,
    /// `IsOnTerrain` from the 1.1 m down trace (mask 10485760): None = no hit (unchanged).
    pub is_on_terrain: Option<bool>,
    /// `MovementPlane = Plane(up, position)` (off-terrain hit only).
    pub update_movement_plane: bool,
}

/// port: ChickenCoop.ServerInit — `range` = `Random.Range(float,float)`, `trace_hit_terrain` = the
/// `GamePhysics.Trace` hit's collider is on the Terrain layer (None: no hit). The slot-3 reservation
/// (`inventory.slotIsReserved = SlotIsReserved`) is the caller's.
#[crate::probe::hit]
pub fn server_init(sun_check_rate: f32, mut range: impl FnMut(f32, f32) -> f32, trace_hit_terrain: Option<bool>) -> CoopInit {
    CoopInit {
        schedule_delay: range(0.0, sun_check_rate),
        schedule_repeat: sun_check_rate,
        is_on_terrain: trace_hit_terrain,
        update_movement_plane: trace_hit_terrain == Some(false),
    }
}

/// port: ChickenCoop.SlotIsReserved — the food production slot (3).
#[crate::probe::hit]
pub fn slot_is_reserved(slot: i32) -> bool {
    slot == 3
}

/// port: ChickenCoop.ScheduleWorkQueue — `CoopWorkQueue.Add(this)` (an `ObjectWorkQueue`: once until run).
#[crate::probe::hit]
pub fn schedule_work_queue(queue: &mut Vec<u64>, coop: u64) {
    if !queue.contains(&coop) {
        queue.push(coop);
    }
}

/// port: ChickenCoop.QueuedWorkJob — whether `UpdateSunValue` runs (any animals).
#[crate::probe::hit]
pub fn queued_work_job(animals: usize) -> bool {
    animals != 0
}

/// port: ChickenCoop+ChickenCoopWorkQueue.RunJob
#[crate::probe::hit]
pub fn run_job(animals: usize) -> bool {
    queued_work_job(animals)
}
