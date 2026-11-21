//! `MeshEnv`: what `RustNavmesh` calls outside itself, and its save inputs.

use crate::navigation::NavLog;
use crate::save::{ProcessorCounts, SaveConfig};
use crate::save_stats::SaveThreadResult;

/// The `RustNav` save convars BeginSave and LogSaveCompleted read.
#[derive(Debug, Clone, Copy)]
pub struct SaveConvars {
    pub delta: SaveConfig,
    /// `RustNav.saveCompression`.
    pub compression: bool,
    /// `RustNav.saveThreads`.
    pub threads: i32,
    /// `RustNav.saveWarnMs`.
    pub warn_ms: f32,
}

/// `RustNavmeshSaveJob.TryBegin`'s arguments past the handle and build params.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveRequest {
    pub path: String,
    pub temp_path: String,
    pub payload: Vec<u8>,
    pub flags: i32,
    pub threads: i32,
    pub debug_delay_ms: i32,
    pub dirty_coords: Option<Vec<i32>>,
    pub delta_path: Option<String>,
    pub delta_existing_bytes: i64,
}

/// What `RustNavmesh` calls outside itself.
pub trait MeshEnv: NavLog {
    /// `RustNavigation.EnsureNewNavmesh` (logs its error).
    fn ensure_new_navmesh(&self) -> bool;
    /// `Time.realtimeSinceStartupAsDouble`.
    fn realtime(&self) -> f64;
    /// `Stopwatch.GetTimestamp` / `Stopwatch.Frequency`.
    fn timestamp(&self) -> i64;
    fn frequency(&self) -> i64;
    /// `RustNavigation.NotifyDefaultNavmeshTileChanged`.
    fn notify_default_tile_changed(&mut self, tx: i32, ty: i32);
    /// `tileBuilder != null`, `SaveGateCatchUp.inProgress`, `OnNavmeshSaveGateLifted`,
    /// `LandParkedResultsOnMainThread`, `GetPendingTilesForNavmeshOnMainThread`, `CancelPendingTilesForOnMainThread`.
    fn has_tile_builder(&self) -> bool;
    fn save_gate_in_progress(&self) -> bool;
    fn on_save_gate_lifted(&mut self);
    fn land_parked_results(&mut self);
    fn pending_tiles(&mut self) -> Vec<(i32, i32)>;
    fn cancel_pending_tiles(&mut self);
    /// `RustNavDoorGates.FlushSaveDeferredDoors` / `HasSaveDeferredDoors`.
    fn flush_save_deferred_doors(&mut self);
    fn has_save_deferred_doors(&self) -> bool;
    /// `saveJob.TryBegin` / `TryReapIfFinished` / `Join`.
    fn save_try_begin(&mut self, req: SaveRequest) -> bool;
    fn save_try_reap(&mut self) -> Option<SaveThreadResult>;
    fn save_join(&mut self) -> SaveThreadResult;
    /// `RecastWrapper.DestroyNavMesh(NavMeshHandle)`.
    fn destroy_navmesh(&mut self);
    fn convars(&self) -> SaveConvars;
    /// `Environment.ProcessorCount` / `SystemInfo.processorCount`, and the static `loggedSaveProcessorCounts`.
    fn processor_counts(&self) -> ProcessorCounts;
    fn logged_save_processor_counts(&self) -> bool;
    fn set_logged_save_processor_counts(&mut self, v: bool);
}
