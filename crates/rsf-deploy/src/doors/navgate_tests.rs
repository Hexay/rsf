use std::collections::HashMap;

use super::bounds::{Bounds, Mat4};
use super::colliders::{Collider, Shape};
use super::lifecycle::{
    AnimatorEnv, DoorLifeEnv, GateEntry, GatesEnv, Occlusion, OcclusionEnv, do_server_destroy, get_closest_nav_mesh_link, on_portal_opened,
    put_animator_to_sleep,
};
use super::navgate::{CacheEntry, GateDef, NavGate, NavGateEnv, RESERVED1, is_nav_gate};
use super::navgate_init::initialize_nav_gate;
use crate::env::Env;

const ID: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

/// A door with one leaf `hinge_L` (handle 2; open = moved 1 m along x) and the leaf's height.
#[derive(Default)]
struct Gate {
    height: f32,
    open: bool,
    reverse: Vec<bool>,
    cache: HashMap<u32, CacheEntry>,
    log: Vec<String>,
    calls: Vec<String>,
}

impl Env for Gate {
    fn can_build(&mut self, _: u64) -> bool {
        false
    }
}

impl NavGateEnv for Gate {
    fn use_unity_navmesh(&mut self) -> bool {
        false
    }
    fn gates_enabled(&mut self) -> bool {
        true
    }
    fn verbose_logs(&mut self) -> bool {
        true
    }
    fn log(&mut self, m: &str) {
        self.log.push(m.to_owned());
    }
    fn cache_get(&mut self, p: u32) -> Option<CacheEntry> {
        self.cache.get(&p).cloned()
    }
    fn cache_set(&mut self, p: u32, e: CacheEntry) {
        self.cache.insert(p, e);
    }
    fn transforms_in_children(&mut self, _: u64) -> Vec<(u64, String)> {
        vec![(1, "door".into()), (2, "Hinge_L".into()), (3, "hinge_l".into())]
    }
    fn model_root_bone(&mut self, _: u64) -> Option<u64> {
        None
    }
    fn busy_collider_roots(&mut self, _: u64) -> Vec<u64> {
        Vec::new()
    }
    fn closed_collider_roots(&mut self, _: u64) -> Vec<u64> {
        Vec::new()
    }
    fn colliders(&mut self, root: u64) -> Option<Vec<Collider>> {
        let x = if self.open { 1.0 } else { 0.0 };
        let shape = Shape::Box { center: [x, self.height * 0.5, 0.0], size: [1.0, self.height, 0.1] };
        Some(vec![Collider { id: root * 10, is_trigger: false, shape, local_to_world: ID }])
    }
    fn world_to_local(&mut self, _: u64) -> Mat4 {
        ID
    }
    fn refresh_nav_aperture(&mut self, g: &mut NavGate) {
        g.aperture_local = g.aperture_raw_local;
    }
    fn animator_initialized(&mut self, _: u64) -> bool {
        true
    }
    fn animator_enabled(&mut self, _: u64) -> bool {
        false
    }
    fn set_animator_enabled(&mut self, _: u64, on: bool) {
        self.calls.push(format!("enabled {on}"));
    }
    fn animator_fire_events(&mut self, _: u64) -> bool {
        true
    }
    fn set_animator_fire_events(&mut self, _: u64, _: bool) {}
    fn animator_active_and_enabled(&mut self, _: u64) -> bool {
        true
    }
    fn animator_set_bool(&mut self, _: u64, name: &'static str, v: bool) {
        match name {
            "open" => self.open = v,
            _ => self.reverse.push(v),
        }
    }
    fn animator_update(&mut self, _: u64, _: f32) {}
}

fn def(can_reverse_open: bool) -> GateDef {
    GateDef { prefab_id: 7, short_name: "door.hinged".into(), can_reverse_open, allow_nav_gate: true }
}

#[test]
fn tall_leaf_gates_and_measures_both_poses() {
    let mut env = Gate { height: 2.0, ..Gate::default() };
    let mut g = NavGate::default();
    initialize_nav_gate(&mut env, 1, &def(true), RESERVED1, &mut g);
    assert!(g.is_gate && is_nav_gate(&mut env, &g));
    assert_eq!(g.swing_roots, Some(vec![2]));
    assert_eq!(g.aperture_raw_local, Bounds { center: [0.0, 1.0, 0.0], extents: [0.5, 1.0, 0.05] });
    let slabs = g.leaf_rest_slabs.clone().unwrap_or_default();
    assert_eq!((slabs.len(), g.leaf_reverse_slab_start), (2, 1));
    assert_eq!(slabs[0].min()[1], -0.6);
    assert!(!env.open, "left closed");
    assert_eq!(env.reverse, [false, true, false, true, true], "snap and capture each restore Reserved1");
    assert!(env.cache[&7].is_gate);
}

#[test]
fn cache_hit_reuses_slabs() {
    let mut env = Gate { height: 2.0, ..Gate::default() };
    let slab = Bounds { center: [9.0; 3], extents: [1.0; 3] };
    let e = CacheEntry { is_gate: true, leaf_rest_slabs: Some(vec![slab]), leaf_reverse_slab_start: 1, leaf_region_local: slab };
    env.cache.insert(7, e);
    let mut g = NavGate::default();
    initialize_nav_gate(&mut env, 1, &def(false), 0, &mut g);
    assert!(g.is_gate);
    assert_eq!(g.leaf_rest_slabs, Some(vec![slab]));
}

#[test]
fn low_leaf_not_gated_and_cached() {
    let mut env = Gate { height: 0.5, ..Gate::default() };
    let mut g = NavGate::default();
    initialize_nav_gate(&mut env, 1, &def(false), 0, &mut g);
    assert!(!g.is_gate && g.swing_roots.is_none() && g.moving_colliders.is_none());
    assert_eq!(env.log, ["RustNav door gate: door.hinged not gated, aperture flat or too low to gate (size (1.00, 0.50, 0.10), top 0.50)"]);
    assert!(!env.cache[&7].is_gate);
    env.log.clear();
    initialize_nav_gate(&mut env, 1, &def(false), 0, &mut g);
    assert!(env.log.is_empty(), "a cached non-gate returns before measuring");
}

#[derive(Default)]
struct Life {
    animator: bool,
    calls: Vec<String>,
}

impl Env for Life {
    fn can_build(&mut self, _: u64) -> bool {
        false
    }
}

impl AnimatorEnv for Life {
    fn has_animator(&mut self, _: u64) -> bool {
        self.animator
    }
    fn log_warning(&mut self, m: &str) {
        self.calls.push(m.to_owned());
    }
    fn recursive_name(&mut self, _: u64) -> String {
        "door".into()
    }
    fn set_animator_enabled(&mut self, _: u64, on: bool) {
        self.calls.push(format!("enabled {on}"));
    }
    fn flags_changed(&mut self, _: u64, old: i32, new: i32) {
        self.calls.push(format!("flags {old}->{new}"));
    }
    fn on_animator_disabled(&mut self, _: u64) {
        self.calls.push("disabled".into());
    }
}

impl GatesEnv for Life {
    fn gates_remove(&mut self, _: u64) -> Option<GateEntry> {
        Some(GateEntry::default())
    }
    fn gate_grid_remove(&mut self, _: [f32; 3], _: u64) {
        self.calls.push("grid".into());
    }
    fn remove_from_neighbour_lists(&mut self, _: u64, _: &GateEntry) {
        self.calls.push("neighbours".into());
    }
    fn is_loading_save(&mut self) -> bool {
        false
    }
    fn apply_doors(&mut self, _: &[u64], _: bool) {}
}

impl DoorLifeEnv for Life {
    fn vehicle_phys_boxes(&mut self, _: u64) -> Option<Vec<u64>> {
        None
    }
    fn set_push_box(&mut self, _: u64, _: bool) {}
    fn animator_set_bool(&mut self, _: u64, _: &'static str, _: bool) {}
    fn base_do_server_destroy(&mut self, _: u64) {
        self.calls.push("base".into());
    }
    fn setup_npc_trigger_box(&mut self, _: u64, _: u64, _: i32, _: f32) {}
}

impl OcclusionEnv for Life {
    fn repartition(&mut self) {
        self.calls.push("repartition".into());
    }
    fn refresh_for_opened_portal(&mut self, _: u64) {
        self.calls.push("refresh".into());
    }
}

#[test]
fn sleep_clears_busy() {
    let mut env = Life { animator: true, ..Life::default() };
    let mut flags = 0x2000 | 0x8;
    put_animator_to_sleep(&mut env, 1, &mut flags);
    assert_eq!(flags, 0x8);
    assert_eq!(env.calls, ["enabled false", "flags 8200->8", "disabled"]);
    let mut env = Life::default();
    put_animator_to_sleep(&mut env, 1, &mut flags);
    assert_eq!(env.calls, ["door has missing model/animator"]);
}

#[test]
fn destroy_unregisters_first() {
    let mut env = Life::default();
    do_server_destroy(&mut env, 1);
    assert_eq!(env.calls, ["grid", "neighbours", "base"]);
}

#[test]
fn closest_link_stops_within_quarter() {
    let links = [(1, [5.0, 0.0, 0.0]), (2, [0.1, 0.0, 0.0]), (3, [0.0; 3])];
    assert_eq!(get_closest_nav_mesh_link(&links, [0.0; 3]), Some(2));
    assert_eq!(get_closest_nav_mesh_link(&[], [0.0; 3]), None);
}

#[test]
fn portal_open_repartitions_when_stale() {
    let mut env = Life::default();
    let o = Occlusion { partition_active: true, occlusion: 1, door_immediate: true, portal_state_version: 2, ..Occlusion::default() };
    on_portal_opened(&mut env, &o, 9);
    on_portal_opened(&mut env, &Occlusion { visibility_portal_version: 2, ..o }, 9);
    assert_eq!(env.calls, ["repartition", "refresh"]);
}
