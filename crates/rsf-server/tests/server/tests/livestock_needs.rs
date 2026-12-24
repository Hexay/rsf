//! `LivestockAnimal.NeedsQueue` on ours' own run (`clocks::needs`): det-ai-short's cow 12631, loaded at
//! 0.9513953 with 3.6090546 s to its next need tick, wants grass (0.95) from the 3.625 s frame on.

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::protobuf::LivestockNeed;

use super::damage_fixture::truth_files;
use super::harness::Harness;
use super::livestock::{patch_truth, spawn_cow};
use crate::clocks::needs::{self, NeedsQueue};
use crate::clocks::pins::Tick;
use crate::clocks::tick::TickData;
use crate::determinism::start::StartFrame;
use crate::entity::Networkable;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::populate::tick::PopulationTick;
use crate::sim::{Content, SimTime};

const DT: f64 = 0.03125;
const SAVED: (f32, f32) = (0.951_395_3, 3.609_054_6);

/// Lockstep, or a free-clock replay with `rsf.livestock.live`.
fn world(lockstep: bool) -> Harness {
    world_with(lockstep, !lockstep, !lockstep)
}

fn world_with(lockstep: bool, live: bool, replay: bool) -> Harness {
    let mut files = truth_files();
    patch_truth(&mut files);
    let content = Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() };
    let set = |c: &mut crate::ServerConfig| {
        c.ai.livestock_live = live;
        c.pins = replay.then(|| "pins.json".into());
        if lockstep {
            c.determ.lockstep = DT;
        }
    };
    let mut h = Harness::with_content(set, content);
    let w = h.sim.world_mut();
    if lockstep {
        let frame = w.resource::<SimTime>().frame;
        w.insert_resource(StartFrame { frame, dt: DT });
    } else {
        at(w, 0.0);
    }
    h
}

/// A cow as the save holds it.
fn cow(w: &mut World, need: (f32, f32)) -> Entity {
    let e = spawn_cow(w, Vec3::new(0.0, 5.0, 0.0), 1, 0.0, false);
    let l = w.get_mut::<Restored>(e).unwrap().into_inner().0.livestock_animal.as_mut().unwrap();
    l.needs = vec![LivestockNeed { need_value: need.0, need_tick: need.1 }; 3];
    e
}

/// A free-clock server's `Time.time`: 100 s on.
fn at(w: &mut World, seconds: f64) {
    w.resource_mut::<SimTime>().now = Duration::from_secs_f64(100.0 + seconds);
}

fn det_frame(w: &mut World, n: u64) {
    let start = w.resource::<StartFrame>().frame;
    w.resource_mut::<SimTime>().frame = start + n;
    crate::clocks::frame(w);
}

fn wants_grass(w: &World, e: Entity) -> bool {
    let needs = crate::clocks::needs(w, e).iter().map(|n| n.0).collect();
    rsf_ai::livestock::Livestock { needs, ..Default::default() }.needs_food()
}

fn queue(w: &World) -> &NeedsQueue {
    &w.resource::<PopulationTick>().1.needs_queue
}

fn next(w: &World, e: Entity) -> f32 {
    crate::clocks::needs(w, e)[0].1
}

fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-3, "{a} for {b}");
}

#[test]
fn a_det_run_makes_a_loaded_cow_want_grass_at_vanillas_frame() {
    let mut h = world(true);
    let w = h.sim.world_mut();
    let e = cow(w, SAVED);
    for n in 1..=115 {
        det_frame(w, n);
    }
    assert_eq!(crate::clocks::needs(w, e)[0].0, SAVED.0, "3.59375 s");
    assert!(!wants_grass(w, e));
    det_frame(w, 116);
    assert_eq!(next(w, e), 5.0);
    assert!(wants_grass(w, e), "{:?}", crate::clocks::needs(w, e));
}

#[test]
fn a_server_whose_herd_cannot_walk_leaves_the_needs_as_loaded() {
    for live in [false, true] {
        let mut h = world_with(false, live, false);
        let w = h.sim.world_mut();
        let e = cow(w, SAVED);
        for s in [3.5, 3.7, 60.0, 3600.0, 7200.0] {
            at(w, s);
            crate::clocks::frame(w);
        }
        assert_eq!(crate::clocks::needs(w, e), vec![SAVED; 3]);
        assert!(!wants_grass(w, e));
        assert_eq!(crate::livestock::condition::unsent_health(w, e), 0.0, "no neglect");
    }
}

#[test]
fn a_replay_with_livestock_live_runs_the_queue_each_frame() {
    let mut h = world(false);
    let w = h.sim.world_mut();
    let e = cow(w, SAVED);
    at(w, 3.5);
    crate::clocks::frame(w);
    assert!(!wants_grass(w, e));
    near(next(w, e), SAVED.1 - 3.5);
    at(w, 3.7);
    crate::clocks::frame(w);
    assert!(wants_grass(w, e));
    let hydration = crate::clocks::needs(w, e)[2];
    assert!(hydration.0 < SAVED.0 && hydration.1 == 5.0, "{hydration:?}");
}

#[test]
fn a_spent_budget_resumes_at_the_next_animal_with_its_own_elapsed_time() {
    let mut h = world(false);
    let w = h.sim.world_mut();
    let herd = [0; 3].map(|_| cow(w, (0.9, 100.0)));
    for t in 1..=4 {
        at(w, f64::from(t));
        needs::run_list(w, || true);
    }
    near(next(w, herd[0]), 96.0);
    near(next(w, herd[1]), 98.0);
    near(next(w, herd[2]), 97.0);
    at(w, 6.0);
    needs::run_list(w, || false);
    for e in herd {
        near(next(w, e), 94.0);
    }
}

#[test]
fn a_replay_with_recorded_jobs_runs_only_those() {
    let mut h = world(false);
    let w = h.sim.world_mut();
    let e = cow(w, SAVED);
    let id = w.get::<Networkable>(e).unwrap().id.0;
    let job = TickData { tt: Some(101.0f32.to_bits()), dt: Some(1.0f32.to_bits()), ..Default::default() };
    let c = &mut w.resource_mut::<SpawnPins>().clocks;
    // the harness's own frames latched "none"
    (c.recorded, c.needs_recorded) = (true, None);
    c.needs.insert(id.to_string(), [Tick::from(job)].into());
    for t in [0.5, 1.5, 3.0] {
        at(w, t);
        crate::clocks::frame(w);
    }
    near(next(w, e), SAVED.1 - 1.0);
}

#[test]
fn a_saved_countdown_goes_on_after_the_load() {
    let mut h = world(false);
    let w = h.sim.world_mut();
    let e = cow(w, SAVED);
    at(w, 5.0);
    crate::clocks::frame(w);
    at(w, 7.0);
    crate::clocks::frame(w);
    let held = crate::clocks::needs(w, e);
    let info = SaveInfo::disk(w.resource::<SimTime>().seconds(), w.resource::<SimTime>().frame);
    let saved = crate::entity::save::save(w, e, info).unwrap().livestock_animal.unwrap();
    assert_eq!(saved.needs.iter().map(|n| (n.need_value, n.need_tick)).collect::<Vec<_>>(), held);

    let mut h = world(false);
    let w = h.sim.world_mut();
    let e = cow(w, held[0]);
    assert_eq!(crate::clocks::needs(w, e)[0], held[0]);
    at(w, 1.0);
    crate::clocks::frame(w);
    near(next(w, e), held[0].1 - 1.0);
}

#[test]
fn a_killed_animal_leaves_the_queue() {
    let mut h = world(true);
    let w = h.sim.world_mut();
    let e = cow(w, SAVED);
    assert!(queue(w).contains(e));
    crate::entity::kill::kill(w, e);
    assert!(!queue(w).contains(e));
}
