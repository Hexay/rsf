//! `BakeStats`: the tile bake's counters (`rustnav.bakestats`), bumped from the main thread and
//! the builder threads alike.

use std::sync::atomic::{AtomicI64, Ordering::Relaxed};

/// `System.Diagnostics.Stopwatch`'s static clock.
pub trait Stopwatch {
    /// `Stopwatch.GetTimestamp`.
    fn timestamp(&self) -> i64;
    /// `Stopwatch.Frequency` (ticks per second).
    fn frequency(&self) -> i64;
}

/// `BakeStats.Stage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    CollectTotal,
    CollectBounds,
    CollectOverlap,
    CollectColliders,
    CollectDoors,
    CollectDoorsQuery,
    CollectDoorsVolumes,
    WorkerTotal,
    WorkerTerrain,
    WorkerSources,
    WorkerYExtent,
    WorkerHeightField,
    WorkerCompact,
    WorkerPolymesh,
    WorkerDetail,
    WorkerNavData,
    MainAddTile,
    WorkerIdle,
}

pub const STAGE_COUNT: usize = 18;
pub const RESULT_CODES: usize = 16;

/// port: Rust.Ai.Gen2.Nav.BakeStats.TicksToMs
pub fn ticks_to_ms(ticks: i64, frequency: i64) -> f64 {
    ticks as f64 * 1000.0 / frequency as f64
}

#[derive(Debug, Default)]
pub struct BakeStats {
    /// `RustNav.bakeStatsEnabled`.
    pub enabled: bool,
    pub stage_ticks: [AtomicI64; STAGE_COUNT],
    pub stage_counts: [AtomicI64; STAGE_COUNT],
    pub result_counts: [AtomicI64; RESULT_CODES],
    pub superseded_results: AtomicI64,
    pub hi_res_tiles: AtomicI64,
    pub lo_res_tiles: AtomicI64,
    pub ticks_with_collect_work: i64,
    pub ticks_budget_limited: i64,
    pub max_collect_queue: i64,
    pub max_worker_queue: i64,
    pub max_result_bag: i64,
}

impl BakeStats {
    /// port: Rust.Ai.Gen2.Nav.BakeStats.AddStage
    pub fn add_stage(&self, stage: Stage, ticks: i64) {
        if self.enabled && ticks > 0 {
            self.stage_ticks[stage as usize].fetch_add(ticks, Relaxed);
            self.stage_counts[stage as usize].fetch_add(1, Relaxed);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.BakeStats.OnResult
    pub fn on_result(&self, result_code: i32, superseded: bool) {
        if !self.enabled {
            return;
        }
        if superseded {
            self.superseded_results.fetch_add(1, Relaxed);
        } else if result_code >= 0 && (result_code as usize) < RESULT_CODES {
            self.result_counts[result_code as usize].fetch_add(1, Relaxed);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.BakeStats.OnTileCollected
    pub fn on_tile_collected(&self, hi_res: bool) {
        if !self.enabled {
            return;
        }
        if hi_res {
            self.hi_res_tiles.fetch_add(1, Relaxed);
        } else {
            self.lo_res_tiles.fetch_add(1, Relaxed);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.BakeStats.OnMainThreadTick
    pub fn on_main_thread_tick(&mut self, collect_queue_depth: i32, worker_queue_depth: i32, result_bag_depth: i32, had_collect_work: bool, budget_limited: bool) {
        if !self.enabled {
            return;
        }
        if had_collect_work {
            self.ticks_with_collect_work += 1;
        }
        if budget_limited {
            self.ticks_budget_limited += 1;
        }
        self.max_collect_queue = self.max_collect_queue.max(collect_queue_depth.into());
        self.max_worker_queue = self.max_worker_queue.max(worker_queue_depth.into());
        self.max_result_bag = self.max_result_bag.max(result_bag_depth.into());
    }
}
