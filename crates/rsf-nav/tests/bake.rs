//! `BakeStats` and `BackgroundTileBuilder`'s save-gate bookkeeping, from the decompile's branches.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use rsf_nav::build::builder::TileBuilder;
use rsf_nav::build::stats::{BakeStats, Stage, Stopwatch, ticks_to_ms};
use rsf_nav::navigation::NavLog;

#[derive(Default)]
struct Log(RefCell<Vec<String>>);

impl NavLog for Log {
    fn log(&self, m: &str) {
        self.0.borrow_mut().push(m.into());
    }
    fn log_warning(&self, m: &str) {
        self.0.borrow_mut().push(format!("W {m}"));
    }
}

struct Clock(i64);

impl Stopwatch for Clock {
    fn timestamp(&self) -> i64 {
        self.0
    }
    fn frequency(&self) -> i64 {
        10_000_000
    }
}

#[test]
fn ticks_to_ms_scales_by_frequency() {
    assert_eq!(ticks_to_ms(10_000_000, 10_000_000), 1000.0);
    assert_eq!(ticks_to_ms(1, 1_000_000_000), 1e-6);
    assert_eq!(ticks_to_ms(-5, 1000), -5.0);
}

#[test]
fn stats_count_only_when_enabled() {
    let mut s = BakeStats::default();
    s.add_stage(Stage::WorkerIdle, 10);
    s.on_result(0, false);
    s.on_tile_collected(true);
    s.on_main_thread_tick(5, 5, 5, true, true);
    assert_eq!(s.stage_counts[Stage::WorkerIdle as usize].load(Relaxed), 0);
    assert_eq!(s.result_counts[0].load(Relaxed) + s.hi_res_tiles.load(Relaxed), 0);
    assert_eq!((s.ticks_with_collect_work, s.max_collect_queue), (0, 0));

    s.enabled = true;
    s.add_stage(Stage::WorkerIdle, 10);
    s.add_stage(Stage::WorkerIdle, 0);
    s.add_stage(Stage::WorkerIdle, -3);
    s.add_stage(Stage::WorkerIdle, 4);
    assert_eq!(s.stage_ticks[17].load(Relaxed), 14);
    assert_eq!(s.stage_counts[17].load(Relaxed), 2);

    s.on_result(3, false);
    s.on_result(3, true);
    s.on_result(16, false);
    s.on_result(-1, false);
    assert_eq!(s.result_counts[3].load(Relaxed), 1);
    assert_eq!(s.superseded_results.load(Relaxed), 1);

    s.on_tile_collected(true);
    s.on_tile_collected(false);
    s.on_tile_collected(false);
    assert_eq!((s.hi_res_tiles.load(Relaxed), s.lo_res_tiles.load(Relaxed)), (1, 2));

    s.on_main_thread_tick(3, 7, 1, true, false);
    s.on_main_thread_tick(2, 9, 0, false, true);
    assert_eq!((s.ticks_with_collect_work, s.ticks_budget_limited), (1, 1));
    assert_eq!((s.max_collect_queue, s.max_worker_queue, s.max_result_bag), (3, 9, 1));
}

fn cancel() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

#[test]
fn pending_tiles_follow_dictionary_order_and_navmesh() {
    let mut b: TileBuilder<u32, ()> = TileBuilder::default();
    for k in [(1, 0, 0), (2, 5, 5), (1, 1, 0), (1, 2, 0)] {
        b.tile_cancellations.try_add(k, cancel());
    }
    b.tile_cancellations.remove(&(1, 0, 0));
    b.tile_cancellations.try_add((1, 9, 9), cancel());
    let mut out = Vec::new();
    b.pending_tiles_for_navmesh(1, &mut out);
    assert_eq!(out, [(9, 9), (1, 0), (2, 0)]);
}

#[test]
fn save_gate_parks_results_and_describes_catch_up() {
    let mut b: TileBuilder<u32, i32> = TileBuilder::default();
    assert_eq!(b.describe_save_gate_catch_up(), "navmesh save catch up: nothing has been parked this session");
    b.add_result(1);
    b.add_result(2);
    b.on_navmesh_save_gate_lifted(&Clock(77));
    assert_eq!(b.gate_lift_timestamp, 77);
    assert!(b.gate_catch_up.valid && b.gate_catch_up.in_progress);
    assert_eq!(b.gate_catch_up.parked, 2);
    b.add_result(3);
    assert_eq!(b.try_take_result(), Some((1, true)));
    assert_eq!(
        b.describe_save_gate_catch_up(),
        "navmesh save catch up in progress: 2 parked, 0 applied, 0 superseded, 1 still parked"
    );
    assert_eq!(b.try_take_result(), Some((2, true)));
    assert_eq!(b.try_take_result(), Some((3, false)));
    assert_eq!(b.try_take_result(), None);

    b.gate_catch_up.in_progress = false;
    b.gate_catch_up.applied = 2;
    b.gate_catch_up.drain_ms = 2.5;
    assert_eq!(b.describe_save_gate_catch_up(), "navmesh save catch up: 2 parked, 2 distinct tiles applied, 0 superseded, drain 3 ms");

    // Drain report: once, only while in progress with nothing parked.
    let log = Log::default();
    b.gate_catch_up.in_progress = true;
    b.gate_lift_timestamp = 50;
    b.parked_results.push_back(4);
    b.report_save_gate_catch_up_if_drained(&Clock(20_000_050), &log);
    assert!(b.gate_catch_up.in_progress && log.0.borrow().is_empty());
    b.parked_results.clear();
    b.report_save_gate_catch_up_if_drained(&Clock(20_000_050), &log);
    b.report_save_gate_catch_up_if_drained(&Clock(30_000_050), &log);
    assert_eq!(b.gate_catch_up.drain_ms, 2000.0);
    assert_eq!(
        *log.0.borrow(),
        ["[RustNav] navmesh save catch up: 2 parked, 2 distinct tiles applied, 0 superseded, drain 2000 ms"]
    );

    b.on_navmesh_save_gate_lifted(&Clock(80));
    assert!(b.gate_catch_up.valid && !b.gate_catch_up.in_progress);
    assert_eq!((b.gate_catch_up.parked, b.gate_catch_up.applied), (0, 0));
}
