//! `BaseMission.MissionInstance` state, position blockers, mission ids and the position
//! generator's cached distances. Breadth pass: unwired. Missions are ids (`BaseMission.id`); the
//! manifest and provider lookups are closures.

use std::collections::HashMap;

use md5::{Digest, Md5};
use rsf_physics::Vec3;

/// `BaseMission.MissionStatus`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum MissionStatus {
    #[default]
    Undefined = 0,
    Active = 1,
    Accomplished = 2,
    Failed = 3,
    Completed = 4,
    Pending = 5,
}

impl MissionStatus {
    pub fn from_name(name: &str) -> Self {
        [Self::Active, Self::Accomplished, Self::Failed, Self::Completed, Self::Pending]
            .into_iter()
            .find(|s| format!("{s:?}") == name)
            .unwrap_or_default()
    }

    /// The saved `(uint)status`.
    pub fn from_number(n: u32) -> Self {
        [Self::Active, Self::Accomplished, Self::Failed, Self::Completed, Self::Pending]
            .into_iter()
            .find(|&s| s as u32 == n)
            .unwrap_or_default()
    }
}

/// `MissionInstance.ObjectiveStatus`; `since_last_think` is the `RealTimeSince` stamp.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ObjectiveStatus {
    pub started: bool,
    pub soft_completed: bool,
    pub block_reset: bool,
    pub completed: bool,
    pub failed: bool,
    pub progress_target: f32,
    pub progress_current: f32,
    pub world_location: Vec3,
    pub since_last_think: f64,
}

impl ObjectiveStatus {
    /// port: BaseMission.MissionInstance.ObjectiveStatus.Reset
    #[crate::probe::hit]
    pub fn reset(&mut self) {
        *self = ObjectiveStatus::default();
    }

    /// port: BaseMission.MissionInstance.ObjectiveStatus.IsObjectiveActive
    #[crate::probe::hit]
    pub fn is_objective_active(&self) -> bool {
        self.started && !self.completed && !self.failed
    }
}

/// `BaseMission.MissionInstance`; entities are uids.
#[derive(Debug, Clone, PartialEq)]
pub struct MissionInstance {
    cached_provider: Option<u64>,
    cached_mission: Option<u32>,
    pub provider_id: u64,
    pub mission_id: u32,
    pub status: MissionStatus,
    pub start_time_utc_seconds: i64,
    pub end_time_utc_seconds: i64,
    pub time_passed: f32,
    /// In insertion order, as the save lists them.
    pub mission_points: Vec<(String, Vec3)>,
    pub spawned_mission_entities: Vec<(String, u64)>,
    /// Its handle in [`BlockedPoints`]; 0 = none.
    pub blocker: u64,
    pub persistent_mission_entities: Vec<u64>,
    pub has_dispensed_rewards: bool,
    player_input_counter: i32,
    pub objective_statuses: Vec<ObjectiveStatus>,
}

impl Default for MissionInstance {
    fn default() -> Self {
        MissionInstance {
            cached_provider: None,
            cached_mission: None,
            provider_id: 0,
            mission_id: 0,
            status: MissionStatus::Undefined,
            start_time_utc_seconds: 0,
            end_time_utc_seconds: 0,
            time_passed: 0.0,
            mission_points: Vec::new(),
            spawned_mission_entities: Vec::new(),
            blocker: 0,
            persistent_mission_entities: Vec::new(),
            has_dispensed_rewards: false,
            player_input_counter: 0,
            objective_statuses: Vec::new(),
        }
    }
}

/// `BaseMission.blockedPoints`, keyed by an instance handle the caller assigns.
#[derive(Debug, Clone, Default)]
pub struct BlockedPoints(pub HashMap<u64, Vec<Vec3>>);

impl MissionInstance {
    pub fn point(&self, identifier: &str) -> Option<Vec3> {
        self.mission_points.iter().find(|(k, _)| k == identifier).map(|p| p.1)
    }

    /// port: BaseMission.MissionInstance.GetMissionProvider — `serverEntities.Find(providerID)` as a provider, cached once found.
    #[crate::probe::hit]
    pub fn get_mission_provider(&mut self, find_provider: impl FnOnce(u64) -> Option<u64>) -> Option<u64> {
        if self.cached_provider.is_none() {
            self.cached_provider = find_provider(self.provider_id);
        }
        self.cached_provider
    }

    /// port: BaseMission.MissionInstance.GetMission — `MissionManifest.GetFromID(missionID)`, cached once found.
    #[crate::probe::hit]
    pub fn get_mission(&mut self, get_from_id: impl FnOnce(u32) -> Option<u32>) -> Option<u32> {
        if self.cached_mission.is_none() {
            self.cached_mission = get_from_id(self.mission_id);
        }
        self.cached_mission
    }

    /// port: BaseMission.MissionInstance.NeedsPlayerInput
    #[crate::probe::hit]
    pub fn needs_player_input(&self) -> bool {
        self.player_input_counter > 0
    }

    /// port: BaseMission.MissionInstance.EnablePlayerInput
    #[crate::probe::hit]
    pub fn enable_player_input(&mut self) {
        self.player_input_counter += 1;
    }

    /// port: BaseMission.MissionInstance.DisablePlayerInput
    #[crate::probe::hit]
    pub fn disable_player_input(&mut self) {
        self.player_input_counter -= 1;
    }

    /// port: BaseMission.MissionInstance.IsActive — Active or Accomplished.
    #[crate::probe::hit]
    pub fn is_active(&self) -> bool {
        matches!(self.status, MissionStatus::Accomplished | MissionStatus::Active)
    }

    /// port: BaseMission.MissionInstance.Reset — its blockers removed; times to `long.MinValue`;
    /// the input counter is kept.
    #[crate::probe::hit]
    pub fn reset(&mut self, handle: u64, blocked: &mut BlockedPoints) {
        remove_position_blockers(blocked, handle);
        self.provider_id = 0;
        self.mission_id = 0;
        self.status = MissionStatus::Undefined;
        self.start_time_utc_seconds = i64::MIN;
        self.end_time_utc_seconds = i64::MIN;
        self.cached_mission = None;
        self.cached_provider = None;
        self.time_passed = 0.0;
        self.mission_points.clear();
        self.spawned_mission_entities.clear();
        self.persistent_mission_entities.clear();
        self.objective_statuses.clear();
        self.has_dispensed_rewards = false;
    }

    /// port: BaseMission.MissionInstance.Facepunch.Pool.IPooled.EnterPool
    #[crate::probe::hit]
    pub fn enter_pool(&mut self, handle: u64, blocked: &mut BlockedPoints) {
        self.reset(handle, blocked);
    }

    /// port: BaseMission.MissionInstance.Facepunch.Pool.IPooled.LeavePool — nothing.
    #[crate::probe::hit]
    pub fn leave_pool(&mut self) {}
}

/// port: BaseMission.AddPositionBlocker — only a pending or active instance; once per point.
#[crate::probe::hit]
pub fn add_position_blocker(blocked: &mut BlockedPoints, handle: u64, instance: &MissionInstance, point: Vec3) {
    if instance.status != MissionStatus::Pending && !instance.is_active() {
        return;
    }
    let set = blocked.0.entry(handle).or_default();
    if !set.contains(&point) {
        set.push(point);
    }
}

/// port: BaseMission.RemovePositionBlockers
#[crate::probe::hit]
pub fn remove_position_blockers(blocked: &mut BlockedPoints, handle: u64) {
    blocked.0.remove(&handle);
}

/// port: BaseMission.get_id — `shortname.ManifestHash()`: MD5 of the lower-cased UTF-8, first four bytes little-endian; 0 for empty.
#[crate::probe::hit]
pub fn mission_id(shortname: &str) -> u32 {
    manifest_hash(shortname)
}

/// `StringEx.ManifestHash` — TODO(exact): C# `ToLower` is culture-sensitive; Rust's Unicode lowering here.
pub fn manifest_hash(s: &str) -> u32 {
    if s.is_empty() {
        return 0;
    }
    let d = Md5::digest(s.to_lowercase().as_bytes());
    u32::from_le_bytes([d[0], d[1], d[2], d[3]])
}

/// port: BaseMission.UpdateMissionValidStateWorkQueue.IsValidToRun — always.
#[crate::probe::hit]
pub fn work_queue_is_valid_to_run() -> bool {
    true
}

/// port: BaseMission.PlayerDisconnected — a real player's active mission that spawned entities
/// fails (`MissionFailed(.., Disconnect)`): the instance's mission id to fail.
#[crate::probe::hit]
pub fn player_disconnected(is_npc: bool, active: Option<(u32, usize)>) -> Option<u32> {
    let (mission, spawn_defs) = active.filter(|_| !is_npc)?;
    (spawn_defs != 0).then_some(mission)
}

/// `BaseMission.PositionGenerator`'s cached distances.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GeneratorDistances {
    pub min_2x: f32,
    pub max_2x: f32,
    pub min_sqr: f32,
    pub max_sqr: f32,
    pub max_2x_sqr: f32,
    pub max_4x: f32,
}

/// port: BaseMission.PositionGenerator.CacheDistanceValues
#[crate::probe::hit]
pub fn cache_distance_values(min_dist: f32, max_dist: f32) -> GeneratorDistances {
    let max_2x = max_dist * 2.0;
    GeneratorDistances { min_2x: min_dist * 2.0, max_2x, min_sqr: min_dist * min_dist, max_sqr: max_dist * max_dist, max_2x_sqr: max_2x * max_2x, max_4x: max_dist * 4.0 }
}

/// port: BaseMission.OnEnable — every generator's `CacheDistanceValues`, from `(min, max)`.
#[crate::probe::hit]
pub fn on_enable(generators: &[(f32, f32)]) -> Vec<GeneratorDistances> {
    generators.iter().map(|&(a, b)| cache_distance_values(a, b)).collect()
}
