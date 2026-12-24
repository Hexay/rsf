//! A fresh magnet crane's PhysX body on the real map.

use std::time::Duration;

use rsf_physics::rigid::bounds::Geom;
use rsf_physics::rigid::record::shape_list;

use crate::item_physics::physx::cars;
use crate::math::Vec3;
use crate::vehicle::engine::Engine;

const CRANE: &str = "assets/content/vehicles/crane_magnet/magnetcrane.entity.prefab";

/// Its convex hulls are only in the collider library, not in truth convexhulls.json.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_crane_joins_the_scene_and_falls_freely() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(CRANE).unwrap();
    let ground = crate::world::terrain_meta_maps::height_map(w).unwrap().height(0.0, 0.0);
    let e = crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, ground + 50.0, 0.0), Vec3::ZERO).unwrap();
    let body = &w.get::<Engine>(e).unwrap().0.car.body;
    let hulls = shape_list(&body.shapes).unwrap().iter().filter(|s| matches!(s.geom, Geom::Convex { .. })).count();
    assert_eq!(hulls, 8, "every convex MeshCollider has its hull");
    for i in 1..20 {
        sim.step(Duration::from_millis(16) * i, Vec::new());
    }
    // a kinematic actor of its own colliders left in the scene would throw it off
    let st = cars::state(sim.world(), e).expect("not in the scene");
    assert!(st.p[1] < ground + 50.0 && st.v[1] < -1.0, "{:?} {:?}", st.p, st.v);
}
