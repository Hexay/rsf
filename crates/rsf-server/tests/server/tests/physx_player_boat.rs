//! A finished player boat's PhysX body on the real map: `PlayerBoat.Init` over blocks spawned at sea.

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};

use crate::item_physics::physx::{PhysxBody, Scene};
use crate::math::Vec3;
use crate::sim::Sim;

const BOAT: u32 = 2_179_628_445;
const HULL: u32 = 1_540_660_144;
const SAIL: u32 = 60_611_771;
/// Open sea.
const AT: Vec3 = Vec3 { x: -700.0, y: 0.0, z: 0.0 };

/// A row of `n` hulls along x with a sail on it, made a boat as `BoatBuildingStation.CreateBoat` does.
fn finished(n: usize) -> (Sim, Entity) {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let half = 1.5 * n as f32;
    let spawn = |w: &mut World, prefab, x: f32, y: f32| crate::entity::spawn::create_entity(w, prefab, Vec3::new(AT.x + x, AT.y + y, AT.z), Vec3::ZERO).unwrap();
    let hulls: Vec<Entity> = (0..n).map(|i| spawn(w, HULL, 3.0 * i as f32 + 1.5 - half, 0.0)).collect();
    for &h in &hulls {
        crate::building::skin::update_skin(w, h, true);
    }
    let sail = spawn(w, SAIL, 0.0, 0.1);
    let boat = spawn(w, BOAT, 0.0, 0.0);
    crate::vehicle::player_boat::init(w, boat, &hulls, &[sail], rsf_physics::v3(half, 1.4, 1.5));
    for i in 0..3 {
        sim.step(Duration::from_micros(62_500) * i, Vec::new());
    }
    (sim, boat)
}

/// `CalculateMass`: 100 a hull, at least 1000; `BaseBoat.ServerInit`'s centre of mass, the hulls' own tensor.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_finished_boat_joins_with_its_blocks_mass() {
    for (hulls, mass) in [(2, 1000.0f32), (12, 1200.0)] {
        let (sim, boat) = finished(hulls);
        let id = match sim.world().get::<PhysxBody>(boat) {
            Some(&PhysxBody::Live { id, .. }) => id,
            b => panic!("not in the scene: {b:?}"),
        };
        let m = sim.world().non_send::<Scene>().world.mass_frame(id);
        // PhysX keeps the inverse mass
        assert_eq!(m.mass, 1.0 / (1.0 / mass), "{hulls} hulls");
        assert_eq!(m.com_pose[..3], [0.0; 3]);
        let [x, y, z] = m.inertia;
        let (least, most) = (x.min(y).min(z), x.max(y).max(z));
        assert!(least > 1.0 && most > least * 1.2, "the blocks' tensor: {:?}", m.inertia);
    }
}
