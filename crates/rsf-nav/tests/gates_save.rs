//! `RustNavDoorGates`, `RustNavigation`, `RustNavmesh`'s save inputs and `RecastWrapper`'s buffer
//! wrappers, from the decompile's branches.

use std::cell::RefCell;

use rsf_nav::build::doors::{Gate, aperture_of, bake_volumes, is_nav_gate_moving_collider};
use rsf_nav::build::gates::{DoorEntry, DoorGates};
use rsf_nav::build::params::{BuildParams, Bounds, PAYLOAD_LEN, Payload};
use rsf_nav::build::tile::Mat4;
use rsf_nav::ffi::{Ptr, V3};
use rsf_nav::navigation::{NavLog, log, log_warning, tunnel_cell_range};
use rsf_nav::recast::{corridor_find_corners, find_path};
use rsf_nav::save::{ProcessorCounts, SaveConfig, SaveJob, SaveWindow, build_save_payload, resolve_save_thread_count};

const ID: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

fn gate() -> Gate {
    let raw = Bounds::new([0.0, 1.0, 0.0], [0.2, 2.0, 1.0]);
    Gate { aperture: aperture_of(&raw), aperture_raw: raw, leaf_slabs: vec![Bounds::new([0.5, 1.0, 0.0], [0.1, 2.0, 0.9])] }
}

#[test]
fn moving_collider_needs_the_set() {
    assert!(!is_nav_gate_moving_collider::<u32>(None, &1));
    assert!(!is_nav_gate_moving_collider::<u32>(Some(&[]), &1));
    assert!(is_nav_gate_moving_collider(Some(&[4u32, 1]), &1));
    assert!(!is_nav_gate_moving_collider(Some(&[4u32, 1]), &2));
}

#[test]
fn has_gate_doors_needs_gates_and_a_door() {
    let mut g: DoorGates<u64> = DoorGates::default();
    assert!(!g.has_gate_doors());
    g.all_doors.try_add(7, DoorEntry::default());
    assert!(g.has_gate_doors());
    g.gates_enabled = false;
    assert!(!g.has_gate_doors());
}

#[test]
fn bake_volumes_cache_per_resolution() {
    let mut g: DoorGates<u64> = DoorGates::default();
    let gt = gate();
    let (want, leaves) = bake_volumes(&gt, &ID, 0.5);
    let v = g.get_bake_volumes(&1, &gt, &ID, true, 0.5);
    assert_eq!((v.volumes, v.leaf_count, v.count), (want.clone(), leaves, want.len()));

    g.all_doors.try_add(1, DoorEntry::default());
    let a = g.get_bake_volumes(&1, &gt, &ID, true, 0.5);
    assert!(g.all_doors.get(&1).is_some_and(|e| e.bake_hi_res.cached && !e.bake_lo_res.cached));
    // A matrix within Vector4 == tolerance and a changed gate: the cache answers.
    let mut near = ID;
    near[3][0] += 1e-6;
    let other = Gate { leaf_slabs: Vec::new(), ..gt.clone() };
    assert_eq!(g.get_bake_volumes(&1, &other, &near, true, 0.5), a);
    // A new radius rebuilds.
    let b = g.get_bake_volumes(&1, &other, &near, true, 0.25);
    assert_eq!((b.leaf_count, b.count), (0, 1));
    // The lo-res slot is separate.
    assert_eq!(g.get_bake_volumes(&1, &gt, &ID, false, 0.25).count, 2);
}

#[test]
fn flush_save_deferred_doors_drains_in_set_order() {
    let mut g: DoorGates<u64> = DoorGates::default();
    assert_eq!(g.flush_save_deferred_doors(), None);
    for d in [3, 1, 2] {
        g.save_deferred.try_add(d, ());
    }
    g.save_deferred.remove(&3);
    g.save_deferred.try_add(9, ());
    assert_eq!(g.flush_save_deferred_doors(), Some(vec![9, 1, 2]));
    assert_eq!(g.flush_save_deferred_doors(), None);
}

#[derive(Default)]
struct Rec(RefCell<Vec<String>>);

impl NavLog for Rec {
    fn log(&self, m: &str) {
        self.0.borrow_mut().push(format!("L {m}"));
    }
    fn log_warning(&self, m: &str) {
        self.0.borrow_mut().push(format!("W {m}"));
    }
}

#[test]
fn logs_carry_the_prefix() {
    let r = Rec::default();
    log(&r, "a");
    log_warning(&r, "b");
    assert_eq!(*r.0.borrow(), ["L [RustNav] a", "W [RustNav] b"]);
}

#[test]
fn tunnel_cells_floor_by_32() {
    let mut b = Bounds::default();
    b.set_min_max([-1.0, 0.0, 0.0], [64.0, 5.0, 32.0]);
    assert_eq!(tunnel_cell_range(&b), (-1, 2, 0, 1));
}

fn window(path: Option<&str>) -> SaveWindow {
    SaveWindow { delta_base_path: path.map(Into::into), delta_base_bytes: 100, tiles_with_data: 10, ..Default::default() }
}

#[test]
fn should_append_delta_branches() {
    let cfg = SaveConfig::default();
    assert!(window(Some("p")).should_append_delta("p", &cfg));
    assert!(!window(Some("p")).should_append_delta("q", &cfg));
    assert!(!window(None).should_append_delta("p", &cfg));
    assert!(!window(Some("p")).should_append_delta("p", &SaveConfig { save_delta: false, ..cfg }));
    assert!(!window(Some("p")).should_append_delta("p", &SaveConfig { has_append_delta: false, ..cfg }));
    let w = SaveWindow { delta_appended_bytes: 50, ..window(Some("p")) };
    assert!(w.should_append_delta("p", &cfg));
    let w = SaveWindow { delta_appended_bytes: 51, ..window(Some("p")) };
    assert!(!w.should_append_delta("p", &cfg));
    assert!(w.should_append_delta("p", &SaveConfig { save_delta_budget: 0.0, ..cfg }));
    let w = SaveWindow { dirty_tiles_since_save: vec![(0, 0); 6], ..window(Some("p")) };
    assert!(!w.should_append_delta("p", &cfg));
    let w = SaveWindow { dirty_tiles_since_save: vec![(0, 0); 5], ..window(Some("p")) };
    assert!(w.should_append_delta("p", &cfg));
}

#[test]
fn dirty_coords_and_payload_layout() {
    assert_eq!(window(None).build_dirty_coords(), None);
    let w = SaveWindow { dirty_tiles_since_save: vec![(1, 2), (3, -4)], ..Default::default() };
    assert_eq!(w.build_dirty_coords(), Some(vec![1, 2, 3, -4]));

    let params = BuildParams { cell_size: 0.25, tile_size: 128.0, max_nodes: 2048, build_detail_mesh: 1, ..Default::default() };
    let p = Payload {
        version: 0,
        params,
        params_hi: BuildParams { cell_size: 0.1, ..params },
        bounds: Bounds { center: [1.0, 2.0, 3.0], extents: [4.0, 5.0, 6.0] },
        tile_num: [7, 8],
    };
    let bytes = build_save_payload(&p, &[(5, 6), (-1, 9)]);
    assert_eq!(bytes.len(), PAYLOAD_LEN + 16);
    assert_eq!(Payload::parse(&bytes), Some(Payload { version: 6, ..p }));
    let i = |o: usize| i32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    assert_eq!([i(124), i(128), i(132), i(136), i(140)], [2, 5, 6, -1, 9]);
}

#[test]
fn save_job_join_takes_the_thread_once() {
    let mut j = SaveJob { thread: Some(std::thread::spawn(|| 42)) };
    assert_eq!(j.join(), Some(42));
    assert_eq!(j.join(), None);
    let mut j: SaveJob<i32> = SaveJob { thread: Some(std::thread::spawn(|| panic!("save"))) };
    assert_eq!(j.join(), Some(0));
}

#[test]
fn save_job_reaps_only_a_finished_thread() {
    let mut idle: SaveJob<i32> = SaveJob::default();
    assert_eq!(idle.try_reap_if_finished(), None);
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let mut j = SaveJob { thread: Some(std::thread::spawn(move || rx.recv().map_or(0, |_| 7))) };
    assert_eq!(j.try_reap_if_finished(), None);
    let _ = tx.send(());
    assert_eq!(j.join(), Some(7));
}

#[test]
fn save_thread_count_and_its_one_log() {
    let r = Rec::default();
    let mut logged = false;
    let cpus = ProcessorCounts { environment: 12, system_info: 12 };
    assert_eq!(resolve_save_thread_count(0, cpus, &mut logged, &r), 4);
    assert_eq!(resolve_save_thread_count(40, cpus, &mut logged, &r), 32);
    assert_eq!(resolve_save_thread_count(3, cpus, &mut logged, &r), 3);
    assert_eq!(resolve_save_thread_count(-1, ProcessorCounts { environment: 1, system_info: 1 }, &mut logged, &r), 1);
    assert_eq!(resolve_save_thread_count(0, ProcessorCounts { environment: 6, system_info: 6 }, &mut logged, &r), 3);
    assert_eq!(
        *r.0.borrow(),
        ["L [RustNav] Navmesh save and load threads: 4 (Environment.ProcessorCount 12, SystemInfo.processorCount 12, rustnav.savethreads 0)"]
    );
}

unsafe extern "C" fn fake_path(_: Ptr, r: *mut u64, _: *const V3, _: *const V3, _: *mut V3, n: *mut i32, _: *mut u64, np: *mut i32, it: i32, _: i32) -> u32 {
    // SAFETY: find_path passes live out-pointers.
    unsafe {
        *r = 5;
        *n = it;
        *np = 3;
    }
    0x4000_0000
}

unsafe extern "C" fn fake_corners(_: Ptr, _: Ptr, _: *mut V3, max: i32, end: *mut u8) -> i32 {
    // SAFETY: corridor_find_corners passes a live out-pointer.
    unsafe { *end = 1 };
    max
}

#[test]
fn recast_wrappers_check_buffers() {
    let null = std::ptr::null_mut();
    let (s, e) = (V3::default(), V3::default());
    let mut r = 0u64;
    let (mut short, mut path, mut polys) = (vec![V3::default(); 255], vec![V3::default(); 256], vec![0u64; 256]);
    // SAFETY: the fakes ignore the handles.
    unsafe {
        assert_eq!(find_path(fake_path, null, &mut r, &s, &e, &mut short, &mut polys, 9, 0), Err("path"));
        assert_eq!(find_path(fake_path, null, &mut r, &s, &e, &mut path, &mut polys[..10], 9, 0), Err("pathPolys"));
        assert_eq!(find_path(fake_path, null, &mut r, &s, &e, &mut path, &mut polys, 9, 0), Ok((0x4000_0000, 9, 3)));
        assert_eq!(r, 5);
        assert_eq!(corridor_find_corners(fake_corners, null, null, &mut short, 300), (255, true));
        assert_eq!(corridor_find_corners(fake_corners, null, null, &mut path, 300), (256, true));
        assert_eq!(corridor_find_corners(fake_corners, null, null, &mut path, 0), (0, false));
        assert_eq!(corridor_find_corners(fake_corners, null, null, &mut short[..0], 4), (0, false));
    }
}
