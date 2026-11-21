//! NpcNoiseManager, NpcFireManager, NpcFoodManager, Spatial.Grid, NPCEncounterTimer.

use rsf_ai::encounter::Encounter;
use rsf_ai::hazards::{FireManager, FoodManager, HazardEnv};
use rsf_ai::math::V3;
use rsf_ai::noise::{Intensity, NoiseEnv, NoiseManager};
use rsf_ai::spatial::Grid;

#[derive(Default)]
struct Env {
    now: f64,
    pos: Vec<(u64, V3)>,
    invalid: Vec<u64>,
    burning: Vec<u64>,
    meat: Vec<u64>,
}

impl Env {
    fn p(&self, id: u64) -> V3 {
        self.pos.iter().find(|e| e.0 == id).map_or([0.0; 3], |e| e.1)
    }
}

impl NoiseEnv for Env {
    fn now(&self) -> f64 {
        self.now
    }
    fn draw_range(&mut self, _s: &'static str, min: f32, _max: f32) -> f32 {
        min
    }
    fn is_valid(&mut self, id: u64) -> bool {
        !self.invalid.contains(&id)
    }
    fn position(&mut self, id: u64) -> V3 {
        self.p(id)
    }
}

impl HazardEnv for Env {
    fn now(&self) -> f64 {
        self.now
    }
    fn draw_range(&mut self, _s: &'static str, min: f32, _max: f32) -> f32 {
        min
    }
    fn is_valid(&mut self, id: u64) -> bool {
        !self.invalid.contains(&id)
    }
    fn position(&mut self, id: u64) -> V3 {
        self.p(id)
    }
    fn has_on_fire_flag(&mut self, id: u64) -> bool {
        self.burning.contains(&id)
    }
    fn is_open_flame_oven_on(&mut self, _id: u64) -> bool {
        false
    }
    fn log_issues(&self) -> bool {
        false
    }
    fn log_warning(&mut self, _m: String) {}
    fn dropped_item_is_meat(&mut self, id: u64) -> Option<bool> {
        self.meat.contains(&id).then_some(true)
    }
    fn is_corpse(&mut self, _id: u64) -> bool {
        false
    }
}

#[test]
fn grid_queries_whole_cells_in_slot_order() {
    let mut g = Grid::new(32, 8096.0);
    g.add(1u64, 0.0, 0.0);
    g.add(2, 1.0, 1.0);
    g.add(3, 100.0, 0.0);
    g.remove(&1);
    g.add(4, 2.0, 2.0);
    let mut r = Vec::new();
    g.query(0.0, 0.0, 5.0, &mut r);
    assert_eq!(r, vec![4, 2], "the freed slot is reused first");
    g.move_to(&3, 3.0, 3.0);
    r.clear();
    g.query(0.0, 0.0, 5.0, &mut r);
    assert_eq!(r, vec![4, 2, 3]);
}

#[test]
fn noises_age_out_and_voice_goes_stale() {
    let mut e = Env { pos: vec![(5, [10.0, 0.0, 10.0]), (6, [12.0, 0.0, 10.0])], ..Default::default() };
    let mut m = NoiseManager::default();
    m.on_voice_chat(&mut e, 5);
    assert!(m.has_player_spoken_near(&mut e, 6, 5, 16.0));
    let mut r = Vec::new();
    m.get_noises_around([10.0, 0.0, 10.0], 1.0, &mut r);
    assert_eq!((r.len(), r[0].intensity, r[0].id), (1, Intensity::Low, 1));
    e.now = 11.0;
    m.remove_old_noises(e.now);
    r.clear();
    m.get_noises_around([10.0, 0.0, 10.0], 1.0, &mut r);
    assert!(r.is_empty());
    m.tick(&mut e);
    assert!(m.recent_voice.is_empty() && m.next_tick_time == 15.0);
}

#[test]
fn fires_and_food() {
    let mut e = Env { pos: vec![(1, [0.0; 3])], burning: vec![1], meat: vec![2], ..Default::default() };
    let mut f = FireManager::default();
    f.add(&mut e, 1);
    e.invalid.push(1);
    let mut r = Vec::new();
    f.get_fires_around(&mut e, [0.0; 3], 5.0, &mut r);
    assert!(r.is_empty(), "invalid fires are dropped from the results");
    f.on_received_signal_server(&mut e, 3, 0, None, Some(Some(1)));
    assert_eq!(f.did_melee_with_fire_recently(&mut e, 3, 3, 10.0), None, "held entity invalid: not on fire");
    let mut food = FoodManager::default();
    assert!(food.add(&mut e, 2, "meat_2") && !food.add(&mut e, 2, "meat_2"));
    assert!(!food.add(&mut e, 9, "x"), "not food");
    assert!(food.remove(&mut e, 2));
}

#[test]
fn encounter_counts_down_and_gives_up() {
    let mut t = Encounter::default();
    assert_eq!(t.last_tick_time(5.0), 5.0);
    t.tick(5.0, true, None, || 1.0);
    assert_eq!(t.remaining, Some(120.0));
    let out = t.tick(15.0, true, Some(10.0), || 12.0);
    assert!(out.gave_up && t.remaining.is_none());
}
