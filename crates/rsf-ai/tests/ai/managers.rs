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
fn projectile_hit_noise_follows_the_weapon() {
    use rsf_ai::noise::HitWeapon;
    let mut e = Env { pos: vec![(1, [9.0, 0.0, 9.0])], ..Default::default() };
    let mut m = NoiseManager::default();
    let at = [1.0, 0.0, 1.0];
    m.on_projectile_hit(&mut e, 1, at, HitWeapon::Projectile { bow: false, silenced: true });
    m.on_projectile_hit(&mut e, 1, at, HitWeapon::Projectile { bow: true, silenced: false });
    m.on_projectile_hit(&mut e, 1, at, HitWeapon::Melee);
    m.on_projectile_hit(&mut e, 1, at, HitWeapon::Other);
    let got: Vec<(Intensity, V3)> = m.noises.iter().map(|n| (n.intensity, n.guessed_initiator_position)).collect();
    assert_eq!(got, vec![(Intensity::Medium, [9.0, 0.0, 9.0]), (Intensity::Low, at), (Intensity::Low, at)]);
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
fn cover_reservations_and_segment_tests() {
    use rsf_ai::cover::{CoverEnv, CoverManager, does_path_intersect_target, segment_sphere_intersection};
    struct C(Vec<u64>);
    impl CoverEnv for C {
        fn is_valid(&mut self, id: u64) -> bool {
            !self.0.contains(&id)
        }
        fn is_dead_combat(&mut self, _id: u64) -> bool {
            false
        }
    }
    let mut m = CoverManager::default();
    m.reserve(100, 1);
    m.reserve(101, 1);
    assert_eq!(m.try_get_cover(1), Some(101));
    assert!(m.cover_to_entity.get(&100).is_none(), "re-reserving releases the old cover");
    m.tick(&mut C(vec![1]));
    assert_eq!(m.try_get_cover(1), None);
    assert!(segment_sphere_intersection([-5.0, 0.0, 0.0], [5.0, 0.0, 0.0], [0.0, 0.5, 0.0], 1.0));
    assert!(!segment_sphere_intersection([-5.0, 0.0, 0.0], [5.0, 0.0, 0.0], [0.0, 2.0, 0.0], 1.0));
    assert!(!segment_sphere_intersection([1.0; 3], [1.0; 3], [1.0; 3], 1.0), "zero-length segment");
    assert!(!does_path_intersect_target(&[[0.0; 3]], [0.0; 3], 1.0));
}

#[test]
fn bark_response_fires_after_delay() {
    use rsf_ai::bark::{Bark, BarkEnv};
    #[derive(Default)]
    struct B(f64, Vec<i32>);
    impl BarkEnv for B {
        fn now(&self) -> f64 {
            self.0
        }
        fn barks_enabled(&self) -> bool {
            true
        }
        fn can_play(&mut self, _v: i32) -> bool {
            true
        }
        fn on_play(&mut self, _v: i32) {
            panic!("a response sets no cooldown");
        }
        fn rpc_play_bark(&mut self, v: i32) {
            self.1.push(v);
        }
    }
    let mut env = B::default();
    let mut b = Bark::default();
    b.tick(&mut env);
    b.play_conversation_response(7, 1.5);
    env.0 = 1.0;
    b.tick(&mut env);
    assert!(env.1.is_empty());
    env.0 = 2.0;
    b.tick(&mut env);
    assert_eq!((env.1.as_slice(), b.response), (&[7][..], None));
}

#[test]
fn near_fire_and_mount_guards() {
    use rsf_ai::guards::{is_target_protected_by_mount, target_is_near_fire};
    use rsf_ai::senses::Facts;
    let t = Facts { id: 4, player: true, position: [10.0, 0.0, 0.0], ..Default::default() };
    assert!(target_is_near_fire([0.0; 3], Some(&t), |_| true, || None, false), "spoke near: no fire needed");
    assert!(target_is_near_fire([0.0; 3], Some(&t), |_| false, || Some([20.0, 0.0, 0.0]), false));
    assert!(!target_is_near_fire([30.0, 0.0, 0.0], Some(&t), |_| false, || Some([20.0, 0.0, 0.0]), true), "owner 20 m away");
    assert!(is_target_protected_by_mount(&t, |_| Some(true)));
    let npc = Facts { npc: true, ..t };
    assert!(!is_target_protected_by_mount(&npc, |_| Some(true)));
}

#[test]
fn a_predicted_target_runs_on_ahead_but_not_sideways() {
    use rsf_ai::fsm::guards::predicted_position;
    let right = [1.0, 0.0, 0.0];
    assert_eq!(predicted_position([2.0, 1.0, 8.0], [0.0, 0.0, -5.5], right, 0.5), [2.0, 1.0, 5.25]);
    assert_eq!(predicted_position([2.0, 1.0, 8.0], [5.5, 0.0, 0.0], right, 0.5), [2.0, 1.0, 8.0]);
}

#[test]
fn pet_queue_stops_at_budget() {
    use rsf_ai::pet::{PetQueueEnv, process_movement_queue};
    struct P(f32, Vec<u64>);
    impl PetQueueEnv for P {
        fn realtime(&mut self) -> f32 {
            self.0 += 0.0004;
            self.0
        }
        fn exists(&mut self, p: u64) -> bool {
            p != 2
        }
        fn do_budgeted_move_update(&mut self, p: u64) {
            self.1.push(p);
        }
    }
    let mut env = P(0.0, Vec::new());
    let mut q: std::collections::VecDeque<u64> = (1..=5).collect();
    process_movement_queue(&mut env, &mut q, 1.0);
    assert_eq!(env.1, vec![1], "2 dequeued (gone), budget spent before 3");
    assert_eq!(q.len(), 3);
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
