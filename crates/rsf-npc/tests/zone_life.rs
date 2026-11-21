//! `AIInformationZone` lifecycle ports and `HumanNPC.CanSeeTarget` against the decompile.

use std::collections::HashMap;

use rsf_ai::math::V3;
use rsf_npc::draws::Draws;
use rsf_npc::human::{can_see_target, can_see_target_entity, HumanSight, LOS_MASK};
use rsf_npc::zone::{CoverPoint, MovePoint, Zone, ZoneHost};
use rsf_npc::zone_grid::Grid;
use rsf_npc::zone_life::{InfoZone, ListedMovePoint, Registry, ZoneLifeHost};

#[derive(Default)]
struct Mock {
    pos: HashMap<u64, V3>,
    players: Vec<u64>,
    blocking_layer: i32,
    visible_masks: Vec<i32>,
    hits: HashMap<u64, V3>,
    rays: Vec<(V3, V3, f32, i32)>,
    local_y: Vec<(u64, f32)>,
    calls: Vec<String>,
    child_moves: Vec<MovePoint>,
    child_covers: Vec<CoverPoint>,
}

impl Draws for Mock {
    fn range(&mut self, _: &'static str, min: f32, _: f32) -> f32 { min }
    fn range_int(&mut self, _: &'static str, min: i32, _: i32) -> i32 { min }
    fn inside_unit_circle(&mut self, _: &'static str) -> (f32, f32) { (0.0, 0.0) }
}

impl ZoneHost for Mock {
    fn position(&mut self, id: u64) -> Option<V3> { self.pos.get(&id).copied() }
    fn point_user(&mut self, _: u64) -> Option<u64> { None }
    fn is_player(&mut self, id: u64) -> bool { self.players.contains(&id) }
    fn is_human_npc(&mut self, _: u64) -> bool { true }
    fn can_see_target(&mut self, npc: u64, target: u64, from_offset: V3) -> bool { can_see_target(self, npc, target, from_offset) }
    fn linecast(&mut self, _: V3, _: V3, _: i32) -> bool { false }
    fn ocean_level(&mut self) -> f32 { 0.0 }
    fn use_grid(&mut self) -> bool { false }
}

impl HumanSight for Mock {
    fn additional_los_blocking_layer(&mut self, _: u64) -> i32 { self.blocking_layer }
    fn is_player_visible_to_us(&mut self, _: u64, _: u64, _: V3, mask: i32) -> bool {
        self.visible_masks.push(mask);
        false
    }
}

impl ZoneLifeHost for Mock {
    fn raycast(&mut self, origin: V3, dir: V3, max: f32, mask: i32) -> Option<V3> {
        self.rays.push((origin, dir, max, mask));
        self.hits.get(&(self.rays.len() as u64)).copied()
    }
    fn set_point_position(&mut self, point: u64, pos: V3) { self.pos.insert(point, pos); }
    fn set_point_local_y(&mut self, point: u64, y: f32) -> V3 {
        self.local_y.push((point, y));
        let p = self.pos[&point];
        [p[0], y + 100.0, p[2]]
    }
    fn update_area_box(&mut self, zone: u64) { self.calls.push(format!("areaBox {zone}")) }
    fn child_cover_points(&mut self, _: u64) -> Vec<CoverPoint> { self.child_covers.clone() }
    fn child_move_points(&mut self, _: u64) -> Vec<MovePoint> { self.child_moves.clone() }
    fn child_nav_mesh_links(&mut self, _: u64) -> Vec<u64> { vec![40] }
    fn child_move_point_paths(&mut self, _: u64) -> Vec<u64> { vec![50] }
    fn init_grid(&mut self, zone: u64, picker: &Zone) -> Option<Grid> {
        self.calls.push(format!("grid {zone} {}", picker.moves.len()));
        None
    }
}

fn mp(id: u64, pos: V3) -> MovePoint {
    MovePoint { id, pos, active: true }
}

#[test]
fn can_see_target_masks() {
    let mut h = Mock { players: vec![2], ..Mock::default() };
    assert!(can_see_target(&mut h, 1, 3, [0.0; 3]), "non-player is always seen");
    assert!(!can_see_target(&mut h, 1, 2, [0.0; 3]));
    h.blocking_layer = 10;
    assert!(!can_see_target_entity(&mut h, 1, 2), "1-arg overload: Vector3.zero offset");
    assert_eq!(h.visible_masks, [LOS_MASK, 0x48A12001 | (1 << 10)]);
}

#[test]
fn mark_dirty_resets_counters_and_clears_on_complete() {
    let mut z = InfoZone::new(1);
    assert!(z.is_dirty, "isDirty starts true");
    let mut m = ListedMovePoint::new(mp(5, [0.0; 3]));
    m.distances.push((6, 1.0));
    m.distances_to_cover.push((7, 2.0));
    z.move_points.push(m);
    (z.is_dirty, z.process_index, z.half_paths, z.path_successes, z.path_fails) = (false, 3, 4, 5, 6);
    z.mark_dirty(false);
    assert_eq!((z.is_dirty, z.process_index, z.half_paths, z.path_successes, z.path_fails), (true, 0, 0, 0, 0));
    assert_eq!(z.move_points[0].distances.len(), 1);
    z.mark_dirty(true);
    assert!(z.move_points[0].distances.is_empty() && z.move_points[0].distances_to_cover.is_empty());
}

#[test]
fn refresh_point_arrays_snapshots_lists() {
    let mut z = InfoZone::new(1);
    z.move_points.push(ListedMovePoint::new(mp(5, [1.0, 2.0, 3.0])));
    z.refresh_point_arrays();
    assert_eq!(z.picker.moves, [mp(5, [1.0, 2.0, 3.0])]);
    z.move_points.clear();
    assert_eq!(z.picker.moves.len(), 1, "array is a copy");
}

#[test]
fn set_move_points_y_hit_and_miss() {
    let mut h = Mock::default();
    h.pos.insert(5, [1.0, 10.0, 1.0]);
    h.pos.insert(6, [2.0, 20.0, 2.0]);
    h.hits.insert(1, [1.0, 7.0, 1.0]);
    let mut z = InfoZone::new(1);
    for (id, p) in [(5, [1.0, 10.0, 1.0]), (6, [2.0, 20.0, 2.0]), (9, [0.0; 3])] {
        z.move_points.push(ListedMovePoint::new(mp(id, p)));
    }
    z.refresh_point_arrays();
    z.set_move_points_y(&mut h, 8454144, 4.0, 8.0, 0.0);
    assert_eq!(h.rays, [([1.0, 14.0, 1.0], [0.0, -1.0, 0.0], 8.0, 8454144), ([2.0, 24.0, 2.0], [0.0, -1.0, 0.0], 8.0, 8454144)], "destroyed point 9 skipped");
    assert_eq!(z.move_points[0].point.pos, [1.0, 7.0 + 0.1, 1.0]);
    assert_eq!(h.local_y, [(6, 0.0)]);
    assert_eq!(z.picker.moves[1].pos, [2.0, 100.0, 2.0], "the array shares the moved point");
}

#[test]
fn unregister_sleepable_removes_first() {
    let mut z = InfoZone::new(1);
    z.sleepables = vec![4, 5, 4];
    z.unregister_sleepable_entity(None);
    z.unregister_sleepable_entity(Some(4));
    assert_eq!(z.sleepables, [5, 4]);
}

#[test]
fn budgeted_tick_processes_first_dirty_zone() {
    let mut zones = vec![InfoZone::new(1), InfoZone::new(2)];
    zones[0].is_dirty = false;
    let mut r = Registry { zones: vec![1, 2], ..Registry::default() };
    r.build_time_test = 10.0;
    r.budgeted_tick(&mut zones, true, 5.0, 1);
    assert!(zones[1].is_dirty, "before buildTimeTest");
    r.budgeted_tick(&mut zones, false, 20.0, 1);
    assert!(zones[1].is_dirty, "AI.move off");
    r.budgeted_tick(&mut zones, true, 20.0, 1);
    assert!(!zones[1].is_dirty);
    assert_eq!((r.last_frame_any_dirty, r.rebuild_start_time), (true, 20.0));
    r.budgeted_tick(&mut zones, true, 21.0, 1);
    assert!(!r.last_frame_any_dirty);
    r.on_disable(2);
    r.on_disable(3);
    assert_eq!(r.zones, [1]);
}

fn cp(id: u64) -> CoverPoint {
    CoverPoint { id, pos: [0.0; 3], forward: [0.0, 0.0, 1.0], cover_dot: 0.5 }
}

#[test]
fn add_points_skip_duplicates_and_mark_dirty() {
    let mut z = InfoZone::new(1);
    z.add_move_point(mp(5, [0.0; 3]));
    z.add_cover_point(cp(6));
    (z.is_dirty, z.process_index) = (false, 3);
    z.add_move_point(mp(5, [9.0; 3]));
    z.add_cover_point(cp(6));
    assert_eq!((z.is_dirty, z.process_index), (false, 3), "already listed: no MarkDirty");
    z.add_cover_point(cp(7));
    assert_eq!((z.is_dirty, z.process_index, z.cover_points.len()), (true, 0, 2));
    assert!(z.picker.moves.is_empty(), "arrays refresh only on RefreshPointArrays");
}

#[test]
fn on_enable_inits_once_and_sets_terrain_y() {
    let mut h = Mock { child_moves: vec![mp(5, [1.0, 10.0, 1.0]), mp(5, [1.0, 10.0, 1.0])], child_covers: vec![cp(6)], ..Mock::default() };
    h.pos.insert(5, [1.0, 10.0, 1.0]);
    let mut r = Registry::default();
    let mut z = InfoZone::new(1);
    z.set_move_point_terrain_y_on_enable = true;
    z.on_enable(&mut r, &mut h);
    assert_eq!(h.calls, ["areaBox 1", "grid 1 1"]);
    assert_eq!((z.move_points.len(), z.picker.covers.len(), z.nav_mesh_links.clone(), z.paths.clone()), (1, 1, vec![40], vec![50]));
    assert_eq!(h.rays, [([1.0, 14.0, 1.0], [0.0, -1.0, 0.0], 8.0, 8454144)]);
    r.on_disable(1);
    z.on_enable(&mut r, &mut h);
    assert_eq!(r.zones, [1]);
    assert_eq!(h.calls.len(), 3, "initd: points and grid not redone");
    assert_eq!(z.move_points.len(), 1);
}
