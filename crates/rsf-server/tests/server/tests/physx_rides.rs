//! Vehicles' Rigidbodies as PhysX bodies: which are simulated as plain ones (`rsf.physx.rides`), and their collision mode.

use bevy_ecs::prelude::*;
use rsf_physx::body_flag::ENABLE_CCD;

use super::physx_player_boat::{boot, one_scene};
use crate::item_physics::physx::{Scene, push, rides};
use crate::math::Vec3;

const ROWBOAT: &str = "assets/content/vehicles/boats/rowboat/rowboat.prefab";
const LOCOMOTIVE: &str = "assets/content/vehicles/trains/locomotive/locomotive.entity.prefab";
const ATTACK_HELI: &str = "assets/content/vehicles/attackhelicopter/attackhelicopter.entity.prefab";
const PEDAL_BIKE: &str = "assets/content/vehicles/bikes/pedalbike.prefab";
const CATAPULT: &str = "assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab";
const RAM:&str = "assets/content/vehicles/siegeweapons/batteringram/batteringram.entity.prefab";

fn spawn<const N: usize>(w: &mut World, paths: [&str; N]) -> [Entity; N] {
    w.resource_mut::<crate::config::ServerConfig>().physx_rides = true;
    let mut x = 0.0;
    paths.map(|path| {
        x += 30.0;
        let id = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
        let data = w.resource::<crate::vehicle::conditionals::data::ModuleData>();
        assert!(data.rides.contains_key(&id), "no vehiclebodies.json record for {path}");
        crate::entity::spawn::create_entity(w, id, Vec3::new(x, 100.0, 0.0), Vec3::ZERO).unwrap()
    })
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn only_helicopters_are_plain_bodies() {
    let _lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    let spawned = spawn(w, [ROWBOAT, LOCOMOTIVE, ATTACK_HELI]);
    let wanted = rides::wanted(w);
    assert_eq!(spawned.map(|e| wanted.contains(&e)), [false, false, true]);
    w.resource_mut::<crate::config::ServerConfig>().physx = false;
    assert!(rides::wanted(w).is_empty(), "a scene of thrown bodies alone holds no ride");
}

/// vehiclebodyflags.json: attack helicopter and bikes ContinuousDynamic, siege weapons Discrete.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn vehicles_have_vanillas_collision_mode() {
    let _lock = one_scene();
    let mut sim = boot();
    let spawned = spawn(sim.world_mut(), [ATTACK_HELI, PEDAL_BIKE, RAM]);
    for i in 0..=2u32 {
        sim.step(std::time::Duration::from_micros(62_500) * i, Vec::new());
    }
    let w = sim.world();
    let flags = spawned.map(|e| push::body(w, e).map(|b| w.non_send::<Scene>().world.body_flags(b.id)));
    assert_eq!(flags, [Some(ENABLE_CCD), Some(ENABLE_CCD), Some(0)]);
}

/// Its engine and fuel tanks are the same boxes twice, on Vehicle_World and Vehicle_Detailed (rides-v1's body 25005).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_scrap_helicopters_twin_colliders_keep_their_own_layers() {
    let _lock = one_scene();
    let mut sim = boot();
    let [heli] = spawn(sim.world_mut(), ["assets/content/vehicles/scrap heli carrier/scraptransporthelicopter.prefab"]);
    for i in 0..=2u32 {
        sim.step(std::time::Duration::from_micros(62_500) * i, Vec::new());
    }
    let w = sim.world_mut();
    let body = w.get::<crate::vehicle::engine::Engine>(heli).unwrap().0.car.body.clone();
    let shapes = crate::item_physics::physx::car_shapes::actor_shapes(w, heli, &body);
    let on = |layer: u32| shapes.shapes().iter().filter(|s| s.layer == layer).count();
    assert_eq!([9, 13, 28].map(on), [1, 26, 4]);
    // 10 colliders and its 3 wheels'
    assert!([10, 13].contains(&on(15)), "{} on Vehicle_World", on(15));
}

/// BaseVehicle.OnPhysicsNeighbourChanged: `rigidBody.WakeUp()`.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_changed_neighbour_wakes_a_sleeping_vehicle() {
    let _lock = one_scene();
    let mut sim = boot();
    let [catapult, far] = spawn(sim.world_mut(), [CATAPULT, RAM]);
    for i in 0..=2u32 {
        sim.step(std::time::Duration::from_micros(62_500) * i, Vec::new());
    }
    let w = sim.world_mut();
    let ids = [catapult, far].map(|e| push::body(w, e).unwrap().id);
    let asleep = |w: &World| ids.map(|id| w.non_send::<Scene>().world.state(id).sleeping == 1);
    for id in ids {
        w.non_send_mut::<Scene>().world.sleep(id);
    }
    assert_eq!(asleep(w), [true, true]);
    let at = w.get::<crate::entity::Transform>(catapult).unwrap().position;
    let around = rsf_physics::vanilla::Bounds { center: at.into(), extents: rsf_physics::v3(1.0, 1.0, 1.0) };
    crate::stability::queue::notify_neighbours(w, around);
    assert_eq!(asleep(w), [false, true]);
}
