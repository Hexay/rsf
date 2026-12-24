//! A fresh boat's PhysX body on the real map.

use std::time::Duration;

use crate::item_physics::physx::{PhysxBody, Scene};
use crate::math::Vec3;

const BOATS: [&str; 3] = [
    "assets/content/vehicles/boats/rowboat/rowboat.prefab",
    "assets/content/vehicles/boats/rhib/rhib.prefab",
    "assets/content/vehicles/submarine/submarinesolo.entity.prefab",
];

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
