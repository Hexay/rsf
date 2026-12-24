//! What hunger does over an animal's daylight hours, on real truth: the needs queue alone, a job a second,
//! no FSM frames (it neither eats nor rests). Expected times are vanilla's constants: `FullnessDecayRate`,
//! `HydrationDecayRate`, `ConsumeThreshold` and `ConVar.Livestock`'s, each of which the console can change.

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_ai::livestock::Livestock;
use rsf_proto::generated::protobuf::{LivestockAnimal, LivestockNeed};

use super::harness::Harness;
use super::livestock::sync_vars;
use super::livestock_live::{BARE, COW, spawn, world, world_with};
use crate::clocks::needs;
use crate::combat::health_port::{health_fraction, max_health};
use crate::entity::saved::Restored;
use crate::livestock::condition;
use crate::sim::SimTime;

const SHEEP: &str = "assets/rust.ai/agents/sheep/sheep.prefab";

/// A grown animal without gene effects, its saved needs `needs`; `tame`: a player once led it (`DecayStarted`).
fn animal(h: &mut Harness, path: &str, tame: bool, needs: &[f32]) -> Entity {
    let w = h.sim.world_mut();
    let e = spawn(w, path, BARE);
    let mut r = w.get_mut::<Restored>(e).unwrap();
    r.0.base_entity.get_or_insert_default().sync_vars = Some(sync_vars(false, 0));
    let needs = needs.iter().map(|&need_value| LivestockNeed { need_value, need_tick: 5.0 }).collect();
    r.0.livestock_animal = Some(Box::new(LivestockAnimal { needs, decay_started: tame, ..Default::default() }));
    e
}

fn set(h: &mut Harness, name: &str, value: &str) {
    let line = format!("{name} {value}");
    let reply = crate::console::run(h.sim.world_mut(), &crate::console::Source::Server, &line);
    assert!(reply.is_some_and(|r| r.contains(value)), "{line}");
}

/// Daylight seconds until `done`, at most `max`.
fn seconds_until(w: &mut World, max: u32, mut done: impl FnMut(&World) -> bool) -> Option<u32> {
    (1..=max).find(|_| {
        w.resource_mut::<SimTime>().now += Duration::from_secs(1);
        needs::run_list(w, || false);
        done(w)
    })
}

fn owner(w: &World, e: Entity) -> Livestock {
    Livestock { needs: crate::clocks::needs(w, e).iter().map(|n| n.0).collect(), ..Default::default() }
}

fn condition(w: &World, e: Entity) -> f32 {
    health_fraction(w, e) + condition::unsent_health(w, e) / max_health(w, e)
}

fn gone(w: &World, e: Entity) -> bool {
    w.get_entity(e).is_err() || crate::livestock::milk::animal_dead(w, e)
}

const FULL: [f32; 3] = [1.0; 3];

#[test]
fn livestock_unfed_and_tame_stops_breeding_after_half_an_hour_and_dies_after_seventy_minutes() {
    for path in [COW, SHEEP] {
        let Some(mut h) = world() else { return };
        let e = animal(&mut h, path, true, &FULL);
        let w = h.sim.world_mut();
        // (1 - 0.95) / 0.001, on a 5 s need tick
        let hungry = seconds_until(w, 100, |w| owner(w, e).needs_food()).unwrap();
        // contentment 0.5 after 500 s, then full health over 3600 s; 0.6 of it stops breeding
        let falls = hungry + seconds_until(w, 1000, |w| condition(w, e) < 1.0).unwrap();
        let starving = falls + seconds_until(w, 1000, |w| owner(w, e).is_starving()).unwrap();
        let paused = starving + seconds_until(w, 3000, |w| condition(w, e) <= 0.6).unwrap();
        assert!(!owner(w, e).needs_water());
        let died = paused + seconds_until(w, 4000, |w| gone(w, e)).unwrap();
        println!("{path}: hungry {hungry} s, weakens {falls} s, starving {starving} s, breeding pause {paused} s, dead {died} s");
        assert!((50..=55).contains(&hungry), "{path} hungry after {hungry} s");
        assert!((500..=510).contains(&falls), "{path} weakens after {falls} s");
        assert!((800..=805).contains(&starving), "{path} starving after {starving} s");
        assert!((1935..=1950).contains(&paused), "{path} at 0.6 after {paused} s");
        assert!((4095..=4115).contains(&died), "{path} died after {died} s");
    }
}

#[test]
fn livestock_unfed_and_wild_stops_at_half_health_or_at_the_floor_the_console_sets() {
    let Some(mut h) = world() else { return };
    let e = animal(&mut h, COW, false, &FULL);
    let w = h.sim.world_mut();
    assert_eq!(seconds_until(w, 10_000, |w| gone(w, e)), None);
    assert!((condition(w, e) - 0.5).abs() < 0.001, "{}", condition(w, e));
    assert!(owner(w, e).needs_water(), "0.05 / 0.00001 s");
    set(&mut h, "livestock.wildconditionfloor", "1");
    let w = h.sim.world_mut();
    seconds_until(w, 4000, |_| false);
    assert!(condition(w, e) > 0.999, "{}", condition(w, e));
    set(&mut h, "livestock.wildconditionfloor", "0");
    assert!(seconds_until(h.sim.world_mut(), 4000, |w| gone(w, e)).is_some(), "no floor: it dies");
}

#[test]
fn livestock_hunger_follows_the_consoles_fall_rise_and_contentment() {
    let Some(mut h) = world() else { return };
    let e = animal(&mut h, COW, true, &[0.0, 1.0, 1.0]);
    set(&mut h, "livestock.conditionfallseconds", "0");
    assert_eq!(seconds_until(h.sim.world_mut(), 6000, |w| condition(w, e) < 1.0), None, "0 turns starvation off");
    set(&mut h, "livestock.conditionfallseconds", "7200");
    let half = seconds_until(h.sim.world_mut(), 7200, |w| condition(w, e) <= 0.5).unwrap();
    assert!((3595..=3605).contains(&half), "half of 7200 s, not {half}");

    let fed = animal(&mut h, COW, true, &[0.4, 1.0, 1.0]);
    set(&mut h, "livestock.conditionfullcontentment", "0.2");
    assert_eq!(seconds_until(h.sim.world_mut(), 150, |w| condition(w, fed) < 1.0), None, "0.25 is content enough");
    set(&mut h, "livestock.conditionfullcontentment", "0.5");
    assert!(seconds_until(h.sim.world_mut(), 10, |w| condition(w, fed) < 1.0).is_some());

    // the floor lifts a wild one's target back to full: the rise alone
    let wild = animal(&mut h, COW, false, &[0.0, 1.0, 1.0]);
    set(&mut h, "livestock.conditionfallseconds", "100");
    seconds_until(h.sim.world_mut(), 100, |_| false);
    set(&mut h, "livestock.wildconditionfloor", "1");
    set(&mut h, "livestock.conditionriseseconds", "200");
    let healed = seconds_until(h.sim.world_mut(), 200, |w| condition(w, wild) > 0.999).unwrap();
    assert!((98..=102).contains(&healed), "half of 200 s, not {healed}");
}

#[test]
fn livestock_tamed_while_the_server_runs_can_starve() {
    let Some(mut h) = world() else { return };
    let e = animal(&mut h, COW, false, &FULL);
    let w = h.sim.world_mut();
    let now = crate::determinism::start::time(w);
    crate::livestock::familiarity::add_at(w, e, 7, 299.0, now);
    assert!(!w.get::<Restored>(e).unwrap().0.livestock_animal.as_ref().unwrap().decay_started);
    crate::livestock::familiarity::add_at(w, e, 7, 1.0, now);
    let died = seconds_until(w, 5000, |w| gone(w, e)).unwrap();
    assert!((4095..=4115).contains(&died), "died after {died} s");
}

#[test]
fn livestock_from_a_save_without_needs_starts_and_lives_like_a_new_animal() {
    let Some(mut h) = world() else { return };
    let new = spawn(h.sim.world_mut(), COW, BARE);
    let old = animal(&mut h, COW, true, &[]);
    // our saves before 119309884 held no livestock record: taming writes one, without needs
    let tamed = animal(&mut h, COW, false, &[]);
    let w = h.sim.world_mut();
    w.get_mut::<Restored>(tamed).unwrap().0.livestock_animal = None;
    let now = crate::determinism::start::time(w);
    crate::livestock::familiarity::add_at(w, tamed, 7, 300.0, now);
    assert!(w.get::<Restored>(tamed).unwrap().0.livestock_animal.as_ref().is_some_and(|l| l.decay_started && l.needs.is_empty()));

    let record = w.get::<Restored>(new).unwrap().0.livestock_animal.as_ref().unwrap();
    let start: Vec<f32> = record.needs.iter().map(|n| n.need_value).collect();
    assert_eq!(start, [0.8, 1.0, 1.0], "what ours saves for a new one");
    for e in [new, old, tamed] {
        assert_eq!(crate::clocks::needs(w, e).iter().map(|n| n.0).collect::<Vec<_>>(), start);
    }
    let tame = animal(&mut h, COW, true, &start);
    let w = h.sim.world_mut();
    let died = seconds_until(w, 5000, |w| gone(w, old)).unwrap();
    println!("a new tame animal without food: dead {died} s");
    assert!(seconds_until(w, 10, |w| gone(w, tame) && gone(w, tamed)).is_some(), "the same needs: within a need tick");
}

#[test]
fn livestock_settings_come_from_the_command_line() {
    let cfg = crate::ServerConfig::from_args(["+rsf.map", "m.map", "+livestock.conditionFallSeconds", "0"].map(String::from)).unwrap();
    let Some(mut h) = world() else { return };
    let e = animal(&mut h, COW, true, &[0.0, 1.0, 1.0]);
    let w = h.sim.world_mut();
    for (k, v) in &cfg.convars {
        w.resource_mut::<crate::conn::convars::ConsoleVars>().set(k, v);
    }
    assert_eq!(seconds_until(w, 1000, |w| condition(w, e) < 1.0), None);
}

#[test]
fn livestock_needs_rest_on_a_server_whose_navmesh_is_missing_or_broken() {
    let broken = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    for navmesh in [None, Some(broken)] {
        let Some(mut h) = world_with(|c| c.ai.navmesh = navmesh.clone()) else { return };
        let e = animal(&mut h, COW, true, &[0.3, 1.0, 1.0]);
        for _ in 0..300 {
            h.advance(Duration::from_millis(100));
        }
        let w = h.sim.world_mut();
        assert!(!needs::runs_own(w), "{navmesh:?}");
        assert_eq!((crate::clocks::needs(w, e)[0], condition(w, e)), ((0.3, 5.0), 1.0), "{navmesh:?}");
    }
}
