//! `BackgroundTileBuilder`'s main-thread bookkeeping: the pending-tile cancellations, the built
//! results the workers hand back, and the results parked while a navmesh save is in flight.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use super::stats::{Stopwatch, ticks_to_ms};
use crate::dict::Dict;
use crate::navigation::{self, NavLog};

/// `TileCancellation` (shared between the request and the dictionary entry).
pub type Cancellation = Arc<AtomicBool>;

/// `NavmeshSaveCatchUpStats`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SaveCatchUp {
    pub valid: bool,
    pub in_progress: bool,
    pub parked: i32,
    pub applied: i32,
    pub superseded: i32,
    pub drain_ms: f64,
}

/// `N` names a `RustNavmesh` (vanilla compares references); `R` is a `TileBuildResult`.
pub struct TileBuilder<N, R> {
    pub tile_cancellations: Dict<(N, i32, i32), Cancellation>,
    /// `finalMainthreadWorkBag` (a `ConcurrentBag` the workers add to).
    pub results: Mutex<VecDeque<R>>,
    pub parked_results: VecDeque<R>,
    pub gate_catch_up: SaveCatchUp,
    pub gate_lift_timestamp: i64,
}

impl<N, R> Default for TileBuilder<N, R> {
    fn default() -> Self {
        Self {
            tile_cancellations: Dict::default(),
            results: Mutex::new(VecDeque::new()),
            parked_results: VecDeque::new(),
            gate_catch_up: SaveCatchUp::default(),
            gate_lift_timestamp: 0,
        }
    }
}

impl<N: PartialEq + Copy, R> TileBuilder<N, R> {
    /// `ConcurrentBag.Add` from a worker.
    pub fn add_result(&self, r: R) {
        self.results.lock().unwrap_or_else(|e| e.into_inner()).push_back(r);
    }

    /// `ConcurrentBag.TryTake`.
    // TODO(exact): Mono's bag takes the caller's own list LIFO, then steals the workers' lists FIFO in list-creation order; this is one FIFO.
    fn take_bag(&self) -> Option<R> {
        self.results.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
    }

    /// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.GetPendingTilesForNavmeshOnMainThread
    pub fn pending_tiles_for_navmesh(&self, navmesh: N, pending: &mut Vec<(i32, i32)>) {
        for (k, _) in self.tile_cancellations.iter() {
            if k.0 == navmesh {
                pending.push((k.1, k.2));
            }
        }
    }

    /// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.OnNavmeshSaveGateLifted
    pub fn on_navmesh_save_gate_lifted(&mut self, clock: &impl Stopwatch) {
        while let Some(r) = self.take_bag() {
            self.parked_results.push_back(r);
        }
        let count = self.parked_results.len() as i32;
        self.gate_catch_up = SaveCatchUp { valid: true, parked: count, in_progress: count > 0, ..Default::default() };
        self.gate_lift_timestamp = clock.timestamp();
    }

    /// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.TryTakeResult
    /// (result, was parked).
    pub fn try_take_result(&mut self) -> Option<(R, bool)> {
        if let Some(r) = self.parked_results.pop_front() {
            return Some((r, true));
        }
        self.take_bag().map(|r| (r, false))
    }

    /// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.ReportSaveGateCatchUpIfDrained
    pub fn report_save_gate_catch_up_if_drained(&mut self, clock: &impl Stopwatch, env: &impl NavLog) {
        if self.gate_catch_up.in_progress && self.parked_results.is_empty() {
            self.gate_catch_up.in_progress = false;
            self.gate_catch_up.drain_ms = ticks_to_ms(clock.timestamp() - self.gate_lift_timestamp, clock.frequency());
            navigation::log(env, &self.describe_save_gate_catch_up());
        }
    }

    /// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.DescribeSaveGateCatchUp
    pub fn describe_save_gate_catch_up(&self) -> String {
        let g = &self.gate_catch_up;
        if !g.valid {
            return "navmesh save catch up: nothing has been parked this session".into();
        }
        if !g.in_progress {
            return format!(
                "navmesh save catch up: {} parked, {} distinct tiles applied, {} superseded, drain {} ms",
                g.parked,
                g.applied,
                g.superseded,
                f0(g.drain_ms)
            );
        }
        format!(
            "navmesh save catch up in progress: {} parked, {} applied, {} superseded, {} still parked",
            g.parked,
            g.applied,
            g.superseded,
            self.parked_results.len()
        )
    }
}

/// .NET `{x:F0}`: midpoints round away from zero (Rust's `{:.0}` rounds them to even).
fn f0(x: f64) -> String {
    format!("{:.0}", x.round())
}
