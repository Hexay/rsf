//! `*AIEvent.Execute`, `BaseAIEvent.get_ExecutionRate` / `TriggerStateChange` against the
//! decompile's branches.

use std::collections::HashMap;

use rsf_ai::math::V3;
use rsf_npc::event::{Event, EventKind, ExecuteRate, Status};
use rsf_npc::host::{Combat, Host};
use rsf_npc::memory::Memory;

#[derive(Default)]
struct Mock {
    time: f32,
    pos: HashMap<u64, V3>,
    combat: HashMap<u64, Combat>,
    mounted: HashMap<u64, bool>,
    attacks: bool,
    ammo: Option<f32>,
    best: Option<Option<u64>>,
    nearest_target: Option<u64>,
    in_range: Option<bool>,
    los: bool,
    lost_range: f32,
    ticks: Vec<(f32, Option<u64>, bool)>,
}

impl Host for Mock {
    fn time(&self) -> f32 { self.time }
    fn realtime(&self) -> f32 { self.time }
    fn range(&mut self, _: &'static str, min: f32, _: f32) -> f32 { min }
    fn range_int(&mut self, _: &'static str, min: i32, _: i32) -> i32 { min }
    fn position(&mut self, id: u64) -> Option<V3> { self.pos.get(&id).copied() }
    fn combat(&mut self, id: u64) -> Option<Combat> { self.combat.get(&id).copied() }
    fn layer(&mut self, _: u64) -> i32 { 0 }
    fn is_reloading(&mut self, _: u64) -> Option<bool> { None }
    fn is_mounted(&mut self, id: u64) -> Option<bool> { self.mounted.get(&id).copied() }
    fn owner_attacks(&self) -> bool { self.attacks }
    fn ammo_fraction(&mut self) -> Option<f32> { self.ammo }
    fn best_target(&mut self) -> Option<Option<u64>> { self.best }
    fn is_target_in_range(&mut self, _: u64) -> Option<bool> { self.in_range }
    fn attack_tick(&mut self, delta: f32, target: Option<u64>, los: bool) { self.ticks.push((delta, target, los)) }
    fn senses_update(&mut self) {}
    fn nearest_player(&mut self, _: f32) -> Option<u64> { None }
    fn nearest_threat(&mut self, _: f32) -> Option<u64> { None }
    fn nearest_target(&mut self, _: f32) -> Option<u64> { self.nearest_target }
    fn is_los(&mut self, _: Option<u64>) -> bool { self.los }
    fn time_since_threat(&mut self) -> f32 { 0.0 }
    fn target_lost_range(&self) -> f32 { self.lost_range }
    fn ignore_safe_zone_players(&self) -> bool { false }
    fn in_safe_zone(&mut self, _: u64) -> bool { false }
    fn blinded(&mut self) -> bool { false }
}

const OWNER: u64 = 1;
const TARGET: u64 = 2;

fn ev(kind: EventKind, inverted: bool) -> Event {
    Event {
        kind,
        id: 7,
        trigger: 3,
        inverted,
        input_slot: 0,
        output_slot: 1,
        owner: OWNER,
        value: 0.0,
        value_max: 0.0,
        execute_timer: 0.0,
        delta_time: 0.0,
        should_execute: false,
        result: false,
        current_duration: 0.0,
        elapsed: 0.0,
        last_execute_time: f32::NEG_INFINITY,
    }
}

fn run(e: &mut Event, h: &mut Mock, m: &mut Memory, status: Status) -> bool {
    e.execute(h, m, OWNER, 0.0, status);
    e.result
}

fn with_target() -> Memory {
    let mut m = Memory::default();
    m.entity.set(Some(TARGET), 0, 0.0);
    m
}

#[test]
fn execution_rate_per_subclass() {
    assert_eq!(EventKind::AttackTick.rate(), ExecuteRate::VeryFast);
    assert_eq!(EventKind::TargetDetected.rate(), ExecuteRate::Slow);
    assert_eq!(EventKind::AmmoBelow.rate(), ExecuteRate::Normal);
    assert_eq!(ExecuteRate::default(), ExecuteRate::Normal);
    let rates: Vec<f32> = [EventKind::TargetDetected, EventKind::AmmoBelow, EventKind::Timer, EventKind::AttackTick]
        .into_iter()
        .map(|k| ev(k, false).execution_rate())
        .collect();
    assert_eq!(rates, [1.0, 0.5, 0.25, 0.1]);
}

#[test]
fn trigger_state_change_hands_back_container_and_source() {
    assert_eq!(ev(EventKind::Timer, false).trigger_state_change(9), (3, 9));
}

#[test]
fn timer_accumulates_delta() {
    let (mut h, mut m) = (Mock::default(), Memory::default());
    let mut e = ev(EventKind::Timer, false);
    e.current_duration = 1.0;
    e.delta_time = 0.6;
    assert!(!run(&mut e, &mut h, &mut m, Status::Running));
    assert!(run(&mut e, &mut h, &mut m, Status::Running));
    let mut inv = ev(EventKind::Timer, true);
    assert!(!run(&mut inv, &mut h, &mut m, Status::Running));
}

#[test]
fn state_error_and_finished() {
    let (mut h, mut m) = (Mock::default(), Memory::default());
    let cases = [
        (EventKind::StateError, Status::Error, true),
        (EventKind::StateError, Status::Finished, false),
        (EventKind::StateFinished, Status::Finished, true),
        (EventKind::StateFinished, Status::Error, false),
    ];
    for (k, s, want) in cases {
        assert_eq!(run(&mut ev(k, false), &mut h, &mut m, s), want, "{k:?} {s:?}");
        assert_eq!(run(&mut ev(k, true), &mut h, &mut m, s), !want, "{k:?} {s:?} inverted");
    }
}

#[test]
fn ammo_below_keeps_inverted_without_iaiattack() {
    let (mut h, mut m) = (Mock::default(), Memory::default());
    assert!(run(&mut ev(EventKind::AmmoBelow, true), &mut h, &mut m, Status::Running));
    h.ammo = Some(0.2);
    let mut e = ev(EventKind::AmmoBelow, false);
    e.value = 0.5;
    assert!(run(&mut e, &mut h, &mut m, Status::Running));
}

#[test]
fn target_and_best_target_detected_write_output() {
    let mut h = Mock { nearest_target: Some(TARGET), ..Mock::default() };
    let mut m = Memory::default();
    assert!(run(&mut ev(EventKind::TargetDetected, false), &mut h, &mut m, Status::Running));
    assert_eq!(m.entity.get(1), Some(TARGET));
    h.best = Some(None);
    assert!(run(&mut ev(EventKind::BestTargetDetected, true), &mut h, &mut m, Status::Running));
    assert_eq!(m.entity.get(1), None);
    h.best = None;
    assert!(run(&mut ev(EventKind::BestTargetDetected, true), &mut h, &mut m, Status::Running));
}

#[test]
fn input_entity_events() {
    let mut h = Mock { attacks: true, los: true, in_range: Some(true), lost_range: 10.0, ..Mock::default() };
    h.pos.insert(OWNER, [0.0, 0.0, 0.0]);
    h.pos.insert(TARGET, [3.0, 50.0, 4.0]);
    let mut m = with_target();
    let mut r = ev(EventKind::InRange, false);
    r.value = 5.0;
    assert!(run(&mut r, &mut h, &mut m, Status::Running), "Distance2D ignores y");
    assert!(run(&mut ev(EventKind::InAttackRange, false), &mut h, &mut m, Status::Running));
    assert!(run(&mut ev(EventKind::IsVisible, false), &mut h, &mut m, Status::Running));
    let mut t = ev(EventKind::AttackTick, false);
    t.delta_time = 0.3;
    assert!(run(&mut t, &mut h, &mut m, Status::Running));
    assert_eq!(h.ticks, [(0.3, Some(TARGET), true)]);
    assert!(!run(&mut ev(EventKind::IsMounted, false), &mut h, &mut m, Status::Running), "not IAIMounted");
    h.mounted.insert(TARGET, false);
    assert!(run(&mut ev(EventKind::IsMounted, true), &mut h, &mut m, Status::Running));
    assert_eq!(m.entity.get(1), Some(TARGET));
}

#[test]
fn target_lost_and_attacked() {
    let mut h = Mock { lost_range: 10.0, time: 5.0, ..Mock::default() };
    h.pos.insert(OWNER, [0.0, 0.0, 0.0]);
    h.pos.insert(TARGET, [0.0, 0.0, 5.0]);
    let mut m = with_target();
    assert!(run(&mut ev(EventKind::TargetLost, false), &mut h, &mut m, Status::Running), "non-combat: Health() 0");
    h.combat.insert(TARGET, Combat { health: 10.0, last_attacker: Some(9), last_attacked_time: 4.0, ..Combat::default() });
    assert!(!run(&mut ev(EventKind::TargetLost, false), &mut h, &mut m, Status::Running));
    h.pos.insert(TARGET, [0.0, 0.0, 11.0]);
    assert!(run(&mut ev(EventKind::TargetLost, false), &mut h, &mut m, Status::Running));

    let mut a = ev(EventKind::Attacked, false);
    assert!(run(&mut a, &mut h, &mut m, Status::Running));
    assert_eq!((m.entity.get(1), a.last_execute_time), (Some(9), 5.0));
    assert!(!run(&mut a, &mut h, &mut m, Status::Running), "lastAttackedTime < previous execute");
}
