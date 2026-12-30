//! A fresh boat's PhysX body on the real map.

use std::time::Duration;

use crate::item_physics::physx::{PhysxBody, Scene};
use crate::math::Vec3;

const BOATS: [&str; 3] = [
    "assets/content/vehicles/boats/rowboat/rowboat.prefab",
    "assets/content/vehicles/boats/rhib/rhib.prefab",
    "assets/content/vehicles/submarine/submarinesolo.entity.prefab",
];

/// `BaseBoat.VehicleFixedUpdate`: a floating RHIB with its engine on and gas given drives along its forward (+z).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_rhib_drives_on_its_thrust() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(BOATS[1]).unwrap();
    let e = crate::entity::spawn::create_entity(w, prefab, Vec3::new(-700.0, 3.0, 0.0), Vec3::ZERO).unwrap();
    let mut z = [0.0f32; 3];
    for i in 1..=192u32 {
        if i > 128 {
            // SetFlags clears On after each step's forces: no fuel aboard
            let w = sim.world_mut();
            crate::base::flags::set(w, e, crate::base::flags::ON, true);
            crate::vehicle::engine::boat_ai_input(w, e, 0.0, 0.9);
        }
        sim.step(Duration::from_micros(62_500) * i, Vec::new());
        if i % 64 == 0 {
            z[i as usize / 64 - 1] = sim.world().get::<crate::entity::Transform>(e).unwrap().position.z;
        }
    }
    let (adrift, driven) = (z[1] - z[0], z[2] - z[1]);
    assert!(driven > adrift.abs() + 5.0, "drifted {adrift} m in 4 s, drove {driven} m");
}

/// Vehicle World meets Vehicle World in Unity's layer matrix, though a dropped item meets neither.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_boat_lands_on_another_vehicle() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let mut spawn = |path: &str, y: f32| {
        let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap();
        crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, y, 0.0), Vec3::ZERO).unwrap()
    };
    let catapult = spawn("assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab", 100.0);
    let boat = spawn(BOATS[1], 106.0);
    let mut above = f32::MAX;
    for i in 0..=48u32 {
        sim.step(Duration::from_micros(62_500) * i, Vec::new());
        let y = |e| sim.world().get::<crate::entity::Transform>(e).unwrap().position.y;
        above = above.min(y(boat) - y(catapult));
    }
    assert!(above > 0.0, "the boat fell through, to {above} m");
}

/// `InvokeHandlerFixedTime.LateUpdate` runs after the physics step: each frame's tick sends the pose that frame's step gave.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_moving_boats_tick_takes_its_own_frames_step() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(BOATS[1]).unwrap();
    let e = crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, 100.0, 0.0), Vec3::ZERO).unwrap();
    // starts the fixed grid at 0: `clocks::fixed` runs no step in the frame it starts in
    sim.step(Duration::ZERO, Vec::new());
    let mut unsent = 0;
    for i in 1..=16u32 {
        sim.step(Duration::from_micros(62_500) * i, Vec::new());
        unsent += u32::from(sim.world().get::<crate::item_physics::net_position::PositionTick>(e).unwrap().changed);
    }
    assert!(sim.world().get::<crate::entity::Transform>(e).unwrap().position.y < 99.0, "it falls");
    assert_eq!(unsent, 0, "frames that ended with a step's move untaken");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn boats_solve_with_the_servers_default_iterations() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let boats = BOATS.map(|path| {
        let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
        crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, 100.0, 0.0), Vec3::ZERO).expect(path)
    });
    for i in 1..20 {
        sim.step(Duration::from_millis(16) * i, Vec::new());
    }
    let w = sim.world();
    let s = w.non_send::<Scene>();
    let got = boats.map(|e| match w.get::<PhysxBody>(e) {
        Some(&PhysxBody::Live { id, .. }) => s.world.solver_iterations(id),
        b => panic!("not in the scene: {b:?}"),
    });
    assert_eq!(got, [(3, 1); 3], "Bootstrap.DedicatedServerStartup's 3, PhysX's 1");
}
