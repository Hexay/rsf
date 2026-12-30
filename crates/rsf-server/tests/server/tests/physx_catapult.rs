//! A catapult's body under PhysX while a player reloads and fires it.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage};

use super::car_lock_rpcs::rpc_id;
use super::damage_fixture::player;
use super::harness::Harness;
use crate::base::flags::{self, RESERVED4, RESERVED7};
use crate::entity::Networkable;
use crate::item_physics::physx::cars;
use crate::math::Vec3;

const CATAPULT: &str = "assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab";
const STEP: Duration = Duration::from_micros(62_500);

/// A catapult that has gone to sleep, a player beside it.
struct Siege {
    h: Harness,
    catapult: Entity,
}

impl Siege {
    fn new() -> Self {
        let mut h = Harness::from_sim(super::player_water::boot_with(|c| c.physx = true));
        h.join(1, 7);
        let me = player(&h, 1);
        let start = crate::entity::bounds::position(h.sim.world(), me).unwrap();
        h.wake(1, Vec3::new(start.x, start.y, start.z));
        let w = h.sim.world_mut();
        let id = w.resource::<crate::truth::Prefabs>().id_of(CATAPULT).unwrap();
        let catapult = crate::entity::spawn::create_entity(w, id, Vec3::new(13.0, 21.0, -123.0), Vec3::ZERO).unwrap();
        let mut s = Self { h, catapult };
        s.run(20.0);
        assert!(s.asleep() && s.stationary(), "it goes to sleep");
        let at = crate::entity::bounds::position(s.h.sim.world(), catapult).unwrap();
        crate::entity::antihack::teleport(s.h.sim.world_mut(), me, Vec3::new(at.x + 2.0, at.y + 0.5, at.z));
        s
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds * 16.0) as u32 {
            let _ = self.h.advance(STEP);
        }
    }

    fn rpc(&mut self, key: &str) {
        let entity = self.h.sim.world().get::<Networkable>(self.catapult).unwrap().id.0;
        let _ = self.h.send(1, RpcMessage { entity, name_id: rpc_id(key), args: Vec::new() }.encode().unwrap());
    }

    fn state(&self) -> rsf_physx::State {
        cars::state(self.h.sim.world(), self.catapult).expect("in the scene")
    }

    fn asleep(&self) -> bool {
        self.state().sleeping == 1
    }

    fn stationary(&self) -> bool {
        flags::has(self.h.sim.world(), self.catapult, RESERVED7)
    }

    fn reloading(&self) -> bool {
        flags::has(self.h.sim.world(), self.catapult, RESERVED4)
    }
}

/// accept-more-v4's catapult 23998: stationary goes with the reload's first progress, comes back ten seconds later.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_reload_wakes_a_sleeping_catapult() {
    let mut s = Siege::new();
    s.rpc("Catapult.SERVER_ReloadStart");
    s.run(0.5);
    assert!(s.reloading(), "the reload runs");
    assert!(!s.asleep() && !s.stationary(), "its arm turns: awake");
    s.rpc("Catapult.SERVER_CancelReload");
    s.run(8.0);
    assert!(!s.reloading() && !s.stationary(), "CarPhysics keeps it awake for ten seconds");
    s.run(4.0);
    assert!(s.stationary(), "asleep again");
}

/// Vanilla's core in data/repro/siege-bodies.txt: inverse inertia at rest with the arm down and all the way back.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_arm_changes_the_tensor() {
    let mut s = Siege::new();
    let inverse = |s: &Siege| s.h.sim.world().get::<crate::vehicle::engine::Engine>(s.catapult).unwrap().0.car.body.inv_inertia;
    let near = |a: rsf_physics::Vec3, b: [f32; 3]| [a.x, a.y, a.z].iter().zip(b).all(|(a, b)| (a / b - 1.0).abs() < 1e-5);
    let down = inverse(&s);
    assert!(near(down, [5.978_291_3e-5, 6.654_492_6e-5, 0.000_231_811_85]), "arm down: {down:?}");
    s.rpc("Catapult.SERVER_ReloadStart");
    s.run(8.0);
    let back = inverse(&s);
    assert!(near(back, [6.168_372e-5, 6.553_828_3e-5, 0.000_280_300_4]), "arm back: {back:?}");
}

/// Two of siege-bodies.txt's three shots, fired asleep: 0.015 m/s down and 0.08 m/s along the next step, no kick.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_sleeping_catapult_loses_its_recoil() {
    let mut s = Siege::new();
    s.rpc("Catapult.SERVER_ReloadStart");
    s.run(25.0);
    assert!(s.asleep(), "it sleeps again");
    s.rpc("Catapult.SERVER_WantsFire");
    s.run(0.0625);
    let v = s.state().v;
    assert!(!s.asleep() && v[1].abs() < 0.1, "awake, not lifted: {v:?}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_shot_pushes_the_catapult() {
    let mut s = Siege::new();
    s.rpc("Catapult.SERVER_ReloadStart");
    s.run(3.0);
    s.rpc("Catapult.SERVER_CancelReload");
    s.run(0.25);
    assert!(!s.reloading());
    let before = s.state();
    s.rpc("Catapult.SERVER_WantsFire");
    s.run(0.0625);
    let after = s.state();
    let dv: Vec<f32> = (0..3).map(|i| after.v[i] - before.v[i]).collect();
    // forward by 5 m/s too, but its braked wheels hold it within the step
    assert!(dv[1] > 0.5 && dv[2] > 0.0, "up and forward: {dv:?}");
}
