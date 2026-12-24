//! A fresh magnet crane's PhysX body on the real map.

use std::time::Duration;

use rsf_physics::rigid::bounds::Geom;
use rsf_physics::rigid::record::shape_list;

use crate::item_physics::physx::cars;
use crate::math::Vec3;
use crate::vehicle::engine::Engine;

const CRANE: &str = "assets/content/vehicles/crane_magnet/magnetcrane.entity.prefab";

/// The actor before its first step where vanilla's is: its mass rounds move it off the Transform by 0.4 mm
/// (tools/tap VehicleStepTap, det-critters' MagnetCrane 22170).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_crane_starts_where_its_mass_rounds_leave_it() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(CRANE).unwrap();
    let e = crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, 100.0, 0.0), Vec3::ZERO).unwrap();
    let [x, y, z, qw] = [0x3234_fd84, 0x3f75_4925, 0x3158_4e2d, 0x3e92_92b7].map(f32::from_bits);
    let held = crate::entity::bounds::StoredRotation::new(rsf_physics::quat(x, y, z, qw));
    let [px, py, pz] = [0xc2cf_4658, 0x4255_452e, 0x42fe_1df8].map(f32::from_bits);
    w.entity_mut(e).insert((crate::entity::Transform { position: Vec3::new(px, py, pz), rotation: held.euler }, held));
    crate::vehicle::car_body_live::create(w, e);
    let body = &w.get::<Engine>(e).unwrap().0.car.body;
    let (b, i) = (body.body2world, body.inertia());
    assert_eq!(body.shapes.len(), 40);
    assert_eq!([i.x, i.y, i.z].map(f32::to_bits), [0x4794_2a54, 0x4697_bc8d, 0x4771_d6ac]);
    let got = [b.q.x, b.q.y, b.q.z, b.q.w, b.p.x, b.p.y, b.p.z].map(f32::to_bits);
    let vanilla = [0x3deb_a164, 0x3f6a_c55a, 0xbe98_cf61, 0x3e73_c3e0, 0xc2cf_4687, 0x4258_456b, 0x42fe_1dc4];
    assert_eq!(got, vanilla, "{got:08x?}");
}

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
