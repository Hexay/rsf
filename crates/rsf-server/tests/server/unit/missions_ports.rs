//! Unit tests of the round-5 missions breadth ports: `notify::mission_*_port`,
//! `spawn_group::dungeon_path_port`, `events::halloween_dungeon_port`, `npc::wake_aiz_port`.

use rsf_physics::v3;
use rsf_server::events::halloween_dungeon_port as hd;
use rsf_server::notify::mission_instance_port::{BlockedPoints, MissionInstance, MissionStatus, add_position_blocker, manifest_hash};
use rsf_server::notify::mission_point_port::{MissionPoint, MissionPoints, get_mission_points, on_enable};
use rsf_server::spawn_group::dungeon_path_port::has_path_to_entrance;
use rsf_server::spawn_group::dungeon_port::Dungeon;

#[test]
fn manifest_hash_ignores_case() {
    assert_eq!(manifest_hash(""), 0);
    assert_eq!(manifest_hash("Tutorial_Bear"), manifest_hash("tutorial_bear"));
    assert_ne!(manifest_hash("a"), manifest_hash("b"));
}

#[test]
fn blockers_only_for_live_instances_and_filter_points() {
    let mut blocked = BlockedPoints::default();
    let mut inst = MissionInstance::default();
    add_position_blocker(&mut blocked, 1, &inst, v3(0.0, 0.0, 0.0));
    assert!(blocked.0.is_empty(), "undefined status");
    inst.status = MissionStatus::Pending;
    add_position_blocker(&mut blocked, 1, &inst, v3(0.0, 0.0, 0.0));
    add_position_blocker(&mut blocked, 1, &inst, v3(0.0, 0.0, 0.0));
    assert_eq!(blocked.0[&1].len(), 1);

    let mut all = MissionPoints::default();
    on_enable(&mut all, 10, MissionPoint { flags: 1 | 8, position: v3(2.0, 0.0, 0.0) });
    on_enable(&mut all, 11, MissionPoint { flags: 1, position: v3(10.0, 0.0, 0.0) });
    on_enable(&mut all, 11, MissionPoint { flags: 1, position: v3(10.0, 0.0, 0.0) });
    let mut pts = Vec::new();
    assert!(get_mission_points(&all, &blocked, &mut pts, v3(0.0, 0.0, 0.0), (0.0, 400.0), 1, 0));
    assert_eq!(pts, vec![v3(10.0, 0.0, 0.0)], "the point 2 m from a blocker is skipped");
    inst.reset(1, &mut blocked);
    assert!(blocked.0.is_empty());
    assert_eq!(inst.start_time_utc_seconds, i64::MIN);
}

#[test]
fn dungeon_flood_fill_reaches_entrance() {
    let res = 5;
    let mut d = Dungeon { grid: vec![false; 25], grid_resolution: res, ..Default::default() };
    for (x, y) in [(3, 0), (3, 1), (2, 1), (1, 1)] {
        d.grid[(y * res + x) as usize] = true;
    }
    assert!(has_path_to_entrance(&d, 1, 1));
    d.grid[(3 * res + 1) as usize] = true;
    assert!(!has_path_to_entrance(&d, 1, 3));
}

struct Portal {
    killed: bool,
    rad: f32,
}

impl hd::DungeonHost for Portal {
    fn time(&self) -> f32 {
        0.0
    }
    fn dungeon_valid(&self, uid: u64) -> bool {
        uid != 0
    }
    fn radiation_curve(&self, t: f32) -> f32 {
        t
    }
    fn set_exit_radiation(&mut self, _: u64, v: f32) {
        self.rad = v;
    }
    fn dungeon_contains_any_players(&self, _: u64) -> bool {
        false
    }
    fn entities_inside(&self, _: u64) -> Vec<(u64, bool)> {
        Vec::new()
    }
    fn block_bag_drop(&mut self, _: u64) {}
    fn kill(&mut self, _: u64) {}
    fn kill_self(&mut self) {
        self.killed = true;
    }
}

#[test]
fn dungeon_collapses_when_spent_and_empty() {
    let cv = hd::DungeonConVars::default();
    let mut s = hd::HalloweenDungeonState { dungeon_uid: 5, ..Default::default() };
    let mut p = Portal { killed: false, rad: 0.0 };
    assert_eq!(hd::use_portal(&mut s, &cv, false), hd::UsePortal::Enter);
    assert_eq!(s.seconds_used, 1.0);
    hd::update(&mut s, &cv, &mut p, 299.0);
    assert!((p.rad - 40.0).abs() < 1e-3 && !p.killed);
    assert_eq!(hd::use_portal(&mut s, &cv, false), hd::UsePortal::Enter);
    hd::update(&mut s, &cv, &mut p, 300.0);
    assert!(p.killed);
}
