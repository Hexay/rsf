//! `RustNavmesh`'s save inputs: the delta-vs-full decision, the dirty-tile coords and the managed
//! payload handed to native's writer, and `RustNavmeshSaveJob`'s background thread.

use std::thread::JoinHandle;

use crate::build::params::{BuildParams, PAYLOAD_LEN, Payload};
use crate::navigation::{self, NavLog};

/// `ManagedNavPayload.Version`.
pub const PAYLOAD_VERSION: i32 = 6;

/// The convars and native capability `ShouldAppendDelta` reads.
#[derive(Debug, Clone, Copy)]
pub struct SaveConfig {
    /// `RustNav.saveDelta`.
    pub save_delta: bool,
    /// `RustNav.saveDeltaBudget`.
    pub save_delta_budget: f32,
    /// `RecastWrapper.HasAppendNavMeshDelta`.
    pub has_append_delta: bool,
}

impl Default for SaveConfig {
    fn default() -> Self {
        Self { save_delta: true, save_delta_budget: 0.5, has_append_delta: true }
    }
}

/// `RustNavmesh`'s save-window fields.
#[derive(Debug, Clone, Default)]
pub struct SaveWindow {
    /// `dirtyTilesSinceSave` (tx, ty).
    pub dirty_tiles_since_save: Vec<(i32, i32)>,
    pub tiles_with_data: i32,
    pub delta_base_path: Option<String>,
    pub delta_base_bytes: i64,
    pub delta_appended_bytes: i64,
}

impl SaveWindow {
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.ShouldAppendDelta
    pub fn should_append_delta(&self, path: &str, cfg: &SaveConfig) -> bool {
        if !cfg.save_delta || !cfg.has_append_delta {
            return false;
        }
        if self.delta_base_path.as_deref() != Some(path) {
            return false;
        }
        let budget = f64::from(cfg.save_delta_budget);
        // TODO(exact): product taken in double (Mono's float evaluation, unconfirmed here); the (float) casts round to f32.
        let over = |a: i64, b: i64| f64::from(a as f32) > f64::from(b as f32) * budget;
        if cfg.save_delta_budget > 0.0 && over(self.delta_appended_bytes, self.delta_base_bytes) {
            return false;
        }
        if cfg.save_delta_budget > 0.0 && over(self.dirty_tiles_since_save.len() as i64, self.tiles_with_data.into()) {
            return false;
        }
        true
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.BuildDirtyCoords
    /// Native's `int32` (tx, ty) pairs; `None` (`IntPtr.Zero`) when nothing is dirty.
    pub fn build_dirty_coords(&self) -> Option<Vec<i32>> {
        if self.dirty_tiles_since_save.is_empty() {
            return None;
        }
        Some(self.dirty_tiles_since_save.iter().flat_map(|&(x, y)| [x, y]).collect())
    }
}

fn put_params(out: &mut Vec<u8>, p: &BuildParams) {
    for v in [p.cell_size, p.cell_height, p.agent_height, p.agent_radius, p.agent_max_climb, p.agent_max_slope, p.tile_size] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&p.partition_type.to_le_bytes());
    out.extend_from_slice(&p.max_nodes.to_le_bytes());
    out.extend_from_slice(&p.min_region_size_meters.to_le_bytes());
    out.extend_from_slice(&[p.filter_low_hanging_obstacles, p.filter_ledge_spans, p.filter_walkable_low_height_spans, p.build_detail_mesh]);
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.BuildSavePayload
/// `ManagedNavPayload` (Pack = 1) then the pending tiles as `int32` pairs; its length is `payloadSize`.
/// `p` carries `BuildParams`, `BuildParamsHiRes`, `CurrentNavmeshBounds` and `tileNum`.
pub fn build_save_payload(p: &Payload, pending_tiles: &[(i32, i32)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(PAYLOAD_LEN + pending_tiles.len() * 8);
    out.extend_from_slice(&PAYLOAD_VERSION.to_le_bytes());
    put_params(&mut out, &p.params);
    put_params(&mut out, &p.params_hi);
    for v in p.bounds.center.iter().chain(&p.bounds.extents) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [p.tile_num[0], p.tile_num[1], pending_tiles.len() as i32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for &(x, y) in pending_tiles {
        out.extend_from_slice(&x.to_le_bytes());
        out.extend_from_slice(&y.to_le_bytes());
    }
    out
}

/// `RustNavmeshSaveJob`: `R` is the `NavmeshSaveThreadResult` its thread fills.
#[derive(Debug, Default)]
pub struct SaveJob<R> {
    pub thread: Option<JoinHandle<R>>,
}

impl<R: Default> SaveJob<R> {
    /// port: Rust.Ai.Gen2.Nav.RustNavmeshSaveJob.Join
    /// Blocks on the save thread and forgets it; `None` with no thread (vanilla would throw).
    /// A panicked thread yields `R::default()`, as `RunOnSaveThread`'s catch leaves `succeeded` false.
    pub fn join(&mut self) -> Option<R> {
        self.thread.take().map(|t| t.join().unwrap_or_default())
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmeshSaveJob.TryReapIfFinished
    pub fn try_reap_if_finished(&mut self) -> Option<R> {
        if !self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            return None;
        }
        self.join()
    }
}

/// `System.Environment.ProcessorCount` and `SystemInfo.processorCount`.
#[derive(Debug, Clone, Copy)]
pub struct ProcessorCounts {
    pub environment: i32,
    pub system_info: i32,
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.ResolveSaveThreadCount
/// `save_threads` is `RustNav.saveThreads`; `logged` the static `loggedSaveProcessorCounts`.
pub fn resolve_save_thread_count(save_threads: i32, cpus: ProcessorCounts, logged: &mut bool, env: &impl NavLog) -> i32 {
    let n = if save_threads > 0 { save_threads.min(32) } else { (cpus.environment / 2).clamp(1, 4) };
    if !*logged {
        *logged = true;
        navigation::log(
            env,
            &format!(
                "Navmesh save and load threads: {n} (Environment.ProcessorCount {}, SystemInfo.processorCount {}, rustnav.savethreads {save_threads})",
                cpus.environment, cpus.system_info
            ),
        );
    }
    n
}
