//! Catapult, ballista and siege tower as PhysX bodies with their own wheels (`vehicle::engine::siege`).

use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::item_physics::physx::Scene;
use crate::math::Vec3;
use crate::vehicle::engine::Engine;

const CATAPULT: &str = "assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab";
const BALLISTA: &str = "assets/content/vehicles/siegeweapons/ballista/ballista.entity.prefab";
const SIEGE_TOWER: &str = "assets/content/vehicles/siegeweapons/siegetower/siegetower.entity.prefab";
const ALL: [&str; 3] = [CATAPULT, BALLISTA, SIEGE_TOWER];

fn spawn_all(w: &mut World) -> [Entity; 3] {
    let mut x = -30.0;
    ALL.map(|path| {
        x += 30.0;
        let id = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
        crate::entity::spawn::create_entity(w, id, Vec3::new(x, 100.0, 0.0), Vec3::ZERO).unwrap()
    })
}

fn height(w: &World, e: Entity) -> f32 {
    w.get::<crate::entity::Transform>(e).unwrap().position.y
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn siege_weapons_have_vanillas_mass_centre_and_wheels() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let spawned = spawn_all(sim.world_mut());
    for i in 0..=2u32 {
        sim.step(Duration::from_micros(62_500) * i, Vec::new());
    }
    let w = sim.world();
    for ((e, path), wheels) in spawned.into_iter().zip(ALL).zip([4, 3, 6]) {
        let id = w.get::<crate::entity::Networkable>(e).unwrap().prefab_id;
        let vanilla = w.resource::<crate::vehicle::conditionals::data::ModuleData>().rides[&id].frame;
        let car = w.non_send::<Scene>().cars.iter().find(|c| c.e == e).unwrap_or_else(|| panic!("not in the scene: {path}"));
        assert_eq!(car.rigs.len(), wheels, "{path}");
        let body = &w.get::<Engine>(e).unwrap().0.car.body;
        assert_eq!((body.mass, body.cmass.p), (vanilla.mass, vanilla.centre_of_mass), "{path}");
        // TODO(exact): the tensor's last bits depend on the spawn position, which the dump doesn't record
        println!("{path}: tensor {:?}, vanilla {:?}", body.inertia(), vanilla.inertia);
    }
}

/// Ballista.ServerInit and SiegeTower.ServerInit: `DisablePhysics()`, `Invoke(EnablePhysics, 1f)`; a catapult has neither.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn ballista_and_siege_tower_hang_for_a_second() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let spawned = spawn_all(sim.world_mut());
    let mut fell = [None; 3];
    for i in 0..=32u32 {
        sim.step(Duration::from_micros(62_500) * i, Vec::new());
        for (e, at) in spawned.into_iter().zip(&mut fell) {
            if at.is_none() && height(sim.world(), e) < 99.99 {
                *at = Some(f64::from(i) * 0.0625);
            }
        }
    }
    let [catapult, ballista, tower] = fell.map(|t| t.unwrap_or(f64::MAX));
    assert!(catapult < 0.5, "catapult fell at {catapult}");
    for t in [ballista, tower] {
        assert!((1.0..1.5).contains(&t), "ballista fell at {ballista}, siege tower at {tower}");
    }
}

/// Its own body tells whether it is stationary: a replay's recorded `Reserved7` written over it each frame, and the
/// body's back in each fixed step, sent an update every network tick (accept-more-v4's ballista 23998).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_recorded_stationary_flag_leaves_a_simulated_body_alone() {
    use crate::base::flags::{self, RESERVED7};
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(BALLISTA).unwrap();
    let ballista = crate::entity::spawn::create_entity(w, id, Vec3::new(13.0, 21.0, -123.0), Vec3::ZERO).unwrap();
    let step = |sim: &mut crate::sim::Sim, i: u32| drop(sim.step(Duration::from_micros(62_500) * i, Vec::new()));
    // DisablePhysics holds it for its first second: a kinematic body that doesn't move reads as asleep
    let asleep = (0..=8).find(|&i| {
        step(&mut sim, i);
        crate::item_physics::physx::cars::state(sim.world(), ballista).is_some_and(|s| s.sleeping == 1)
    });
    let asleep = asleep.expect("it falls asleep");
    let w = sim.world_mut();
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);
    crate::vehicle::track_pins::claim_stationary(w, ballista, [(0.0, false), (1e6, true)].into(), None);
    for i in asleep + 1..=asleep + 4 {
        step(&mut sim, i);
        assert!(flags::has(sim.world(), ballista, RESERVED7), "asleep and nobody on it, step {i}");
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn without_physx_siege_weapons_get_no_engine() {
    let mut sim = super::player_water::boot_with(|c| c.physx = false);
    let w = sim.world_mut();
    assert_eq!(spawn_all(w).map(|e| w.get::<Engine>(e).is_some()), [false; 3]);
}
