use std::cell::RefCell;

use rsf_nav::build::params::{Bounds, BuildParams, Payload};
use rsf_nav::managed::{Managed, MeshEnv, SaveConvars, SaveRequest, Tile};
use rsf_nav::navigation::NavLog;
use rsf_nav::save::{ProcessorCounts, SaveConfig};
use rsf_nav::save_stats::{SaveStats, SaveThreadResult, completion_line};

#[derive(Default)]
struct Fake {
    logs: RefCell<Vec<String>>,
    notified: Vec<(i32, i32)>,
    begun: Vec<SaveRequest>,
    reap: Option<SaveThreadResult>,
    begin_ok: bool,
    gate_lifted: u32,
    logged: bool,
}

impl NavLog for Fake {
    fn log(&self, m: &str) {
        self.logs.borrow_mut().push(format!("I {m}"));
    }
    fn log_warning(&self, m: &str) {
        self.logs.borrow_mut().push(format!("W {m}"));
    }
    fn log_error(&self, m: &str) {
        self.logs.borrow_mut().push(format!("E {m}"));
    }
}

impl MeshEnv for Fake {
    fn ensure_new_navmesh(&self) -> bool {
        true
    }
    fn realtime(&self) -> f64 {
        12.5
    }
    fn timestamp(&self) -> i64 {
        0
    }
    fn frequency(&self) -> i64 {
        10_000_000
    }
    fn notify_default_tile_changed(&mut self, tx: i32, ty: i32) {
        self.notified.push((tx, ty));
    }
    fn has_tile_builder(&self) -> bool {
        true
    }
    fn save_gate_in_progress(&self) -> bool {
        false
    }
    fn on_save_gate_lifted(&mut self) {
        self.gate_lifted += 1;
    }
    fn land_parked_results(&mut self) {}
    fn pending_tiles(&mut self) -> Vec<(i32, i32)> {
        vec![(1, 2)]
    }
    fn cancel_pending_tiles(&mut self) {}
    fn flush_save_deferred_doors(&mut self) {}
    fn has_save_deferred_doors(&self) -> bool {
        false
    }
    fn save_try_begin(&mut self, req: SaveRequest) -> bool {
        self.begun.push(req);
        self.begin_ok
    }
    fn save_try_reap(&mut self) -> Option<SaveThreadResult> {
        self.reap.take()
    }
    fn save_join(&mut self) -> SaveThreadResult {
        self.reap.take().unwrap_or_default()
    }
    fn destroy_navmesh(&mut self) {}
    fn convars(&self) -> SaveConvars {
        SaveConvars { delta: SaveConfig::default(), compression: true, threads: 0, warn_ms: 0.0 }
    }
    fn processor_counts(&self) -> ProcessorCounts {
        ProcessorCounts { environment: 8, system_info: 8 }
    }
    fn logged_save_processor_counts(&self) -> bool {
        self.logged
    }
    fn set_logged_save_processor_counts(&mut self, v: bool) {
        self.logged = v;
    }
}

fn mesh(nx: i32, ny: i32) -> Managed {
    let tiles = (0..ny).flat_map(|y| (0..nx).map(move |x| Tile { tx: x, ty: y, ..Tile::default() })).collect();
    let params = BuildParams { cell_size: 0.5, tile_size: 64.0, agent_radius: 0.5, ..BuildParams::default() };
    let payload = Payload { params, params_hi: params, bounds: Bounds::new([0.0; 3], [64.0 * nx as f32, 100.0, 64.0 * ny as f32]), ..Payload::default() };
    Managed { has_handle: true, tiles: Some(tiles), tile_num: [nx, ny], payload, debug_name: "default".into(), ..Managed::default() }
}

#[test]
fn mark_tile_as_built_counts_once_and_logs_full_build() {
    let (mut m, mut env) = (mesh(2, 1), Fake::default());
    m.emit_tile_change_events = true;
    m.window.delta_base_path = Some("a.navmesh".into());
    let t = m.get_tile(1, 0);
    assert_eq!(t, Some(1));
    assert_eq!(m.get_tile(2, 0), None);
    m.mark_tile_as_built(t, true, &mut env);
    m.mark_tile_as_built(t, true, &mut env);
    assert_eq!((m.num_built_tiles, m.tile_change_version, m.tile_data_version), (1, 2, 2));
    assert_eq!(m.window.dirty_tiles_since_save, vec![(1, 0)]);
    m.mark_tile_as_built(m.get_tile(0, 0), false, &mut env);
    assert_eq!(env.notified, vec![(1, 0), (1, 0), (0, 0)]);
    assert_eq!(m.last_full_build_seconds, 12.5);
    assert!(env.logs.borrow().iter().any(|l| l == "I [RustNav] Navmesh 'default' is now fully built in 12.50 seconds (2 tiles)."));
    assert_eq!(m.consume_save_window(), (1, 2));
    assert!(m.window.dirty_tiles_since_save.is_empty() && m.tiles.as_ref().is_some_and(|t| !t[1].dirty_since_save));
}

#[test]
fn save_flight_begins_reaps_and_takes_a_follow_up() {
    let (mut m, mut env) = (mesh(1, 1), Fake { begin_ok: true, ..Fake::default() });
    assert!(m.begin_save("w.navmesh", &mut env));
    assert!(m.is_save_in_flight);
    let req = &env.begun[0];
    assert_eq!((req.temp_path.as_str(), req.flags, req.threads, req.delta_path.clone()), ("w.navmesh.new", 3, 4, None));
    assert_eq!(&req.payload[116..136], &[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
    assert!(!m.begin_save("x.navmesh", &mut env));
    assert_eq!(m.follow_up_path.as_deref(), Some("x.navmesh"));
    m.poll_save(&mut env);
    assert!(m.is_save_in_flight);
    env.reap = Some(SaveThreadResult { stats: SaveStats { succeeded: true, bytes: 900, ..SaveStats::default() }, warning: None });
    m.poll_save(&mut env);
    assert!(!m.is_save_in_flight && m.last_save_stats.valid && m.last_save_stats.pending_tiles == 1);
    assert_eq!((m.window.delta_base_path.as_deref(), m.window.delta_base_bytes), (Some("w.navmesh"), 900));
    assert_eq!(env.gate_lifted, 1);
    m.poll_save(&mut env);
    assert_eq!(env.begun.len(), 2);
    assert_eq!(m.follow_up_path, None);
}

#[test]
fn begin_save_failure_drops_the_delta_base() {
    let (mut m, mut env) = (mesh(1, 1), Fake::default());
    m.window.delta_base_path = Some("w.navmesh".into());
    assert!(!m.begin_save("w.navmesh", &mut env));
    assert_eq!(m.window.delta_base_path, None);
    assert_eq!(m.last_save_stats.failure.as_deref(), Some("the save thread could not be started"));
    assert!(env.begun[0].delta_path.is_some());
}

#[test]
fn door_box_notifies_each_touched_tile() {
    let (mut m, mut env) = (mesh(4, 4), Fake::default());
    m.emit_tile_change_events = true;
    m.notify_door_box_tiles_changed([-32.0, 0.0, -32.0], [1.0, 1.0, 40.0], [1.0, 0.0], &mut env);
    assert_eq!(env.notified, vec![(2, 1), (2, 2), (2, 3), (3, 1), (3, 2), (3, 3)]);
}

#[test]
fn completion_line_matches_vanilla_format() {
    let s = SaveStats { valid: true, succeeded: true, main_ms: 1.0, thread_ms: 2.0, bytes: 10, delta_budget: 0.5, pending_tiles: 3, ..SaveStats::default() };
    assert_eq!(
        completion_line(&s, 3.5),
        "[RustNav] Successfully saved navmesh (3 pending tiles) in 3.5 ms, full, main 1.0 ms, thread 2.0 ms (id 0), replace 0.0 ms (None), 10 bytes on disk, appended 0 of a 0 byte base (budget 0.5), 3 pending tiles, 0 tiles dirty since the last save (version delta 0)"
    );
}
