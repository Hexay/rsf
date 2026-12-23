//! Vehicle decay on a live server's `InvokeHandler` (`vehicle::decay`): each class left alone loses health
//! per run, and one in use loses none.

use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::global::NetworkableId;

use super::harness::Harness;
use super::invoke_effects::{BALLOON, BIKE, CAR, HELI, HORSE, ROWBOAT, SEAT, SUB, TUG, WAGON, WORKCART, live, spawn, stay};
use crate::combat::state::health;
use crate::conn::convars::ConsoleVars;
use crate::entity::Networkable;
use crate::entity::groups::SubscriberIndex;
use crate::entity::invoke_handler::{InvokeHandler, Key};
use crate::entity::saved::Restored;
use crate::math::Vec3;
use crate::net::ConnId;
use crate::vehicle::engine::{Engine, boat_decay, horse, train_car};
use crate::vehicle::{Vehicle, decay};

const AT: Vec3 = Vec3::new(5.0, 1.0, 5.0);
const LONG_AGO: f32 = -1.0e6;

/// The synthetic truth has no such variable, and `set` skips unknown names.
fn convar(h: &mut Harness, name: &str, value: &str) {
    let v = serde_json::json!([{"fullName": name, "current": value, "type": "Single", "flags": ["ServerAdmin"], "variable": true}]);
    h.sim.world_mut().insert_resource(ConsoleVars::from_json(&v.to_string()).unwrap());
}

/// `prefab` spawned and never used since [`LONG_AGO`].
fn idle(h: &mut Harness, prefab: u32) -> Entity {
    let e = spawn(h.sim.world_mut(), prefab, AT);
    if let Some(mut en) = h.sim.world_mut().get_mut::<Engine>(e) {
        let v = &mut en.0;
        v.car.last_engine_on_time = LONG_AGO;
        v.ride.last_used = LONG_AGO;
        v.heli.last_engine_on_time = LONG_AGO;
        v.balloon.last_blast = LONG_AGO;
        v.boat.last_used_fuel = LONG_AGO;
        v.sub.last_used = LONG_AGO;
        v.horse.last_ridden = LONG_AGO;
    }
    e
}

/// The health one run of `method` takes: its first is due 30–60 s after the spawn, the next 60 ± 6 s on.
fn lost_per_run(h: &mut Harness, e: Entity, method: &'static str) -> f32 {
    let first = h.sim.world().resource::<InvokeHandler>().queued().iter().find(|a| a.key == Key::named(e, method)).copied();
    let first = first.unwrap_or_else(|| panic!("{method} is not scheduled"));
    assert!((30.0..=60.0).contains(&first.initial) && (first.repeat, first.random) == (60.0, 6.0), "{method}: {first:?}");
    let full = health(h.sim.world(), e);
    stay(h, 29);
    assert_eq!(health(h.sim.world(), e), full, "{method} ran early");
    stay(h, 33);
    let once = full - health(h.sim.world(), e);
    stay(h, 66);
    let twice = full - health(h.sim.world(), e);
    assert!((twice - 2.0 * once).abs() < 0.01, "{method}: {once} then {twice}");
    once
}

fn near(got: f32, want: f32) {
    assert!((got - want).abs() < 0.01, "lost {got}, vanilla {want}");
}

#[test]
fn an_idle_car_decays_by_its_convar() {
    let mut h = live();
    let e = idle(&mut h, CAR);
    near(lost_per_run(&mut h, e, decay::CAR), 500.0 / 864.0);
    convar(&mut h, "modularcar.outsidedecayminutes", "10");
    let before = health(h.sim.world(), e);
    stay(&mut h, 66);
    near(before - health(h.sim.world(), e), 50.0);
}

#[test]
fn every_other_idle_class_decays() {
    let day = 1440.0;
    for (prefab, method, minutes) in [
        (BIKE, decay::BIKE, day),
        (HELI, decay::HELI, 480.0),
        (BALLOON, decay::BALLOON, 180.0),
        (ROWBOAT, boat_decay::DECAY, 180.0),
        (TUG, boat_decay::DECAY, 2160.0),
        (SUB, decay::SUB, 180.0),
        (HORSE, horse::DECAY, 360.0),
    ] {
        let mut h = live();
        let e = idle(&mut h, prefab);
        near(lost_per_run(&mut h, e, method), 500.0 / minutes);
    }
}

#[test]
fn a_vehicle_in_use_does_not_decay() {
    for (prefab, method) in [(CAR, decay::CAR), (HELI, decay::HELI), (BIKE, decay::BIKE), (ROWBOAT, boat_decay::DECAY)] {
        let mut h = live();
        stay(&mut h, 700);
        let e = spawn(h.sim.world_mut(), prefab, AT);
        assert_eq!(lost_per_run(&mut h, e, method), 0.0, "{method}: used within its grace time");
    }
}

#[test]
fn a_fresh_modules_rolled_health_is_saved() {
    let mut h = live();
    let e = spawn(h.sim.world_mut(), HELI, AT);
    crate::vehicle::modular_car::set_up_module(h.sim.world_mut(), e, 40.0);
    let saved = h.sim.world().get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.base_combat.as_deref().map(|c| c.health));
    assert_eq!((health(h.sim.world(), e), saved), (40.0, Some(40.0)));
}

#[test]
fn a_train_car_left_alone_dies_after_its_minutes() {
    for (prefab, minutes) in [(WORKCART, 3.0_f32), (WAGON, 12.0)] {
        let mut h = live();
        convar(&mut h, "traincar.decayminutes", "3");
        let e = spawn(h.sim.world_mut(), prefab, AT);
        // no track in this world: `killofftracktrains`
        crate::entity::invoke::cancel(h.sim.world_mut(), e, crate::entity::invoke::Invoke::KillMessage);
        let alive = |h: &Harness| h.sim.world().get_entity(e).is_ok();
        stay(&mut h, minutes as u32 * 60 - 2);
        assert!(alive(&h));
        assert!(h.sim.world().get::<Vehicle>(e).unwrap().train_decay.decaying_for > 60.0, "{} counts", train_car::DECAY_TICK);
        stay(&mut h, 68);
        let left = h.sim.world().get::<Vehicle>(e).map(|v| v.train_decay);
        assert!(!alive(&h), "{prefab:x} of {minutes} min still there: {left:?}");
    }
}

/// A workcart (3 min to live) that `killofftracktrains` leaves alone: no track in this world.
fn workcart(h: &mut Harness, at: Vec3) -> Entity {
    let e = spawn(h.sim.world_mut(), WORKCART, at);
    crate::entity::invoke::cancel(h.sim.world_mut(), e, crate::entity::invoke::Invoke::KillMessage);
    e
}

/// `decayingFor`, `None` once the car is gone.
fn decaying_for(h: &Harness, e: Entity) -> Option<f32> {
    h.sim.world().get::<Vehicle>(e).map(|v| v.train_decay.decaying_for)
}

fn joined(h: &mut Harness) -> Entity {
    h.join(1, 7);
    h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)]
}

/// The 3 minutes count from the last tick with somebody aboard, up to 66 s before they left.
fn dies_its_minutes_later(h: &mut Harness, cars: &[Entity]) {
    stay(h, 113);
    assert!(cars.iter().all(|&e| decaying_for(h, e).is_some()), "died early");
    stay(h, 135);
    assert!(cars.iter().all(|&e| decaying_for(h, e).is_none()), "outlived its minutes");
}

#[test]
fn a_seated_passenger_restarts_a_train_cars_decay() {
    let mut h = live();
    convar(&mut h, "traincar.decayminutes", "3");
    let e = workcart(&mut h, AT);
    let w = h.sim.world_mut();
    let seat = spawn(w, SEAT, AT);
    crate::children::parenting::set_parent(w, seat, Some(e), 0, true, false);
    stay(&mut h, 130);
    assert!(decaying_for(&h, e) > Some(50.0));
    let p = joined(&mut h);
    crate::vehicle::mount::mount_player(h.sim.world_mut(), p, seat, AT);
    stay(&mut h, 300);
    assert_eq!(decaying_for(&h, e), Some(0.0), "somebody is in its seat");
    crate::vehicle::dismount::dismount_player_lite(h.sim.world_mut(), p, seat);
    h.disconnect(1);
    dies_its_minutes_later(&mut h, &[e]);
}

#[test]
fn a_sleeper_on_one_car_keeps_the_whole_train() {
    let mut h = live();
    convar(&mut h, "traincar.decayminutes", "3");
    let p = joined(&mut h);
    h.disconnect(1);
    let [front, rear, lone] = [0.0, 20.0, 40.0].map(|z| workcart(&mut h, Vec3::new(5.0, 1.0, z)));
    let w = h.sim.world_mut();
    let id = |w: &World, e: Entity| NetworkableId(w.get::<Networkable>(e).unwrap().id.0);
    let (front_id, rear_id) = (id(w, front), id(w, rear));
    w.get_mut::<Restored>(front).unwrap().0.base_train.get_or_insert_default().rear_coupling_id = rear_id;
    w.get_mut::<Restored>(rear).unwrap().0.base_train.get_or_insert_default().front_coupling_id = front_id;
    crate::parent::set_parent(w, p, Some(rear));
    stay(&mut h, 300);
    assert_eq!([front, rear, lone].map(|e| decaying_for(&h, e)), [Some(0.0), Some(0.0), None]);
    crate::parent::set_parent(h.sim.world_mut(), p, None);
    dies_its_minutes_later(&mut h, &[front, rear]);
}
