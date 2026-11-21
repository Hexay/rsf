//! LivestockAnimal's ported queries, cases from the decompile.

use rsf_ai::livestock::{Acquaintance, Convars, DayActivity, Gene, Livestock, LivestockEnv, Population, flags};
use rsf_ai::math::V3;

#[derive(Default)]
struct Env {
    t: f32,
    flags: u32,
    night: bool,
    live: Vec<(u64, V3)>,
    dead: Vec<u64>,
    sent: Vec<(u32, bool)>,
}

impl LivestockEnv for Env {
    fn time(&self) -> f32 {
        self.t
    }
    fn has_flag(&self, f: u32) -> bool {
        self.flags & f != 0
    }
    fn set_flag_networked(&mut self, f: u32, v: bool) {
        self.sent.push((f, v));
    }
    fn is_night(&self) -> bool {
        self.night
    }
    fn entity_exists(&mut self, id: u64) -> bool {
        self.live.iter().any(|e| e.0 == id)
    }
    fn entity_position(&mut self, id: u64) -> Option<V3> {
        self.live.iter().find(|e| e.0 == id).map(|e| e.1)
    }
    fn is_destroyed(&mut self, _id: u64) -> bool {
        false
    }
    fn is_dead(&mut self, id: u64) -> bool {
        self.dead.contains(&id)
    }
    fn gene_scale(&mut self, _g: Gene) -> f32 {
        1.0
    }
    fn own_is_dead(&mut self) -> bool {
        false
    }
    fn own_position(&mut self) -> V3 {
        [0.0; 3]
    }
    fn player_dead_sleeping_or_destroyed(&mut self, _id: u64) -> bool {
        false
    }
}

#[test]
fn curiosity_follow_gates() {
    let mut e = Env { live: vec![(7, [15.0, 0.0, 15.0])], ..Default::default() };
    let cv = Convars::default();
    let mut a = Livestock { needs: vec![0.8], ..Default::default() };
    assert!(!a.would_follow_out_of_curiosity(&mut e, &cv, Some(7), 5.0), "21.2 m > curiousBreakDistance 20");
    e.live[0].1 = [10.0, 0.0, 10.0];
    assert!(a.would_follow_out_of_curiosity(&mut e, &cv, Some(7), 5.0));
    assert!(!a.would_follow_out_of_curiosity(&mut e, &cv, Some(7), 4.9), "below trustToFollow");
    a.needs = vec![0.69];
    assert!(!a.would_follow_out_of_curiosity(&mut e, &cv, Some(7), 5.0), "too hungry");
    e.flags = flags::LYING_IN;
    a.on_its_feet_in.set(0.0, 0.0);
    assert!(a.is_off_its_feet(&e) && a.is_settling_down(&e));
    a.is_curious = true;
    assert!(a.acts_curious());
}

#[test]
fn pose_reads_follow_flags_and_timers() {
    let mut e = Env { t: 100.0, flags: flags::SLEEPING, ..Default::default() };
    let mut a = Livestock::default();
    a.pose_held_for.set(e.t, 8.0);
    assert!(!a.is_lying_down(&e), "8 < BedDownDuration 8.2");
    a.pose_held_for.set(e.t, 9.0);
    assert!(a.is_lying_down(&e));
    e.flags = flags::RESTING;
    assert!(a.is_lying_down(&e), "9 >= LieDownDuration 5.2");
    assert!(Livestock::is_holding_a_pose_flag(&e));
    e.flags = 0;
    assert!(!a.is_lying_down(&e));
    a.head_coming_up_for.set(e.t, 1.0);
    assert!(a.is_head_down(&e), "1 < RaiseHeadDuration 1.7");
    a.start_getting_up(e.t, 5.2, 2.0);
    assert!((a.on_its_feet_in.get(e.t) - 2.0).abs() < 1e-5, "settle already past: rise only");
    a.startled = true;
    assert!(a.take_startle() && !a.take_startle());
}

#[test]
fn day_budget_decays_and_skips_night() {
    let mut e = Env::default();
    let mut a = Livestock { activity_weights: Some(vec![1.0; 4]), ..Default::default() };
    a.tick_day_budget(&e, DayActivity::Grazing, 30.0);
    let d = (-0.1f64).exp() as f32;
    let w = vec![d, d + 30.0, d, d];
    assert_eq!(a.activity_weights.as_ref(), Some(&w));
    e.night = true;
    a.tick_day_budget(&e, DayActivity::Grazing, 30.0);
    assert_eq!(a.activity_weights.as_ref(), Some(&w));
}

#[test]
fn memory_and_breeding_gates() {
    let mut e = Env { t: 50.0, live: vec![(7, [1.0, 2.0, 3.0])], ..Default::default() };
    let cv = Convars::default();
    let mut a = Livestock { aggressor: Some(7), home_tc: Some(9), home_position: [4.0, 0.0, 0.0], ..Default::default() };
    a.last_aggression.set(e.t, 10.0);
    assert_eq!(a.try_get_remembered_aggressor(&mut e, &cv), Some(7));
    a.last_aggression.set(e.t, 46.0);
    assert_eq!(a.try_get_remembered_aggressor(&mut e, &cv), None, "past grudgeDuration 45");
    assert_eq!(a.home_position(&mut e), [4.0, 0.0, 0.0], "TC gone: stored home");
    a.clear_herd_distress(e.t);
    assert!(!a.herd_mate_recently_hurt(e.t));
    assert!(!a.may_breed(&mut e, &cv, &Population::default()), "not bonded");
    a.acquaintances = Some(vec![Acquaintance { user_id: 1, seconds: 900.0 }]);
    assert!(a.may_breed(&mut e, &cv, &Population::default()));
    let full = Population([(3, 300)].into_iter().collect());
    a.species = Some(3);
    assert!(!a.may_breed(&mut e, &cv, &full), "species at cap");
    assert!(a.is_dependent(), "a female is always dependent");
    e.flags = flags::CALVING;
    assert!(a.is_calving(&e), "flag set, not carrying");
}
