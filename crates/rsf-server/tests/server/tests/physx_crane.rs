//! A fresh magnet crane's PhysX body on the real map.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::rigid::bounds::Geom;
use rsf_physics::rigid::record::shape_list;

use crate::item_physics::physx::cars;
use crate::math::Vec3;
use crate::vehicle::engine::Engine;

const CRANE: &str = "assets/content/vehicles/crane_magnet/magnetcrane.entity.prefab";

/// det-critters' MagnetCrane 22170 at its spawn (position, rotation).
const SPAWN: [u32; 7] = [0xc2cf_4658, 0x4255_452e, 0x42fe_1df8, 0x3234_fd84, 0x3f75_4925, 0x3158_4e2d, 0x3e92_92b7];

pub(super) fn place(w: &mut World, e: Entity, pose: [u32; 7]) {
    let [px, py, pz, x, y, z, qw] = pose.map(f32::from_bits);
    let held = crate::entity::bounds::StoredRotation::new(rsf_physics::quat(x, y, z, qw));
    w.entity_mut(e).insert((crate::entity::Transform { position: Vec3::new(px, py, pz), rotation: held.euler }, held));
}

fn crane_at_spawn(w: &mut World) -> Entity {
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(CRANE).unwrap();
    let e = crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, 100.0, 0.0), Vec3::ZERO).unwrap();
    place(w, e, SPAWN);
    crate::vehicle::car_body_live::create(w, e);
    e
}

/// The arm's colliders and the Animator's write to its own node over 12 fixed steps: the pose before steps 2 to 12 and
/// the automatic tensor MagnetCrane.VehicleFixedUpdate then finds (tools/tap VehicleStepTap, the crane above).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_cranes_shapes_follow_its_animator() {
    const STEPS: [([u32; 7], [u32; 3]); 11] = [
        ([0xc2cf_46a6, 0x4255_3f9b, 0x42fe_1d2b, 0x39d1_37c0, 0x3f75_4fe0, 0x39ac_fc00, 0x3e92_6596], [0x47b9_0fa9, 0x4795_b38c, 0x46b8_4d28]),
        ([0xc2cf_46c2, 0x4255_3dec, 0x42fe_1c8d, 0x3a85_f290, 0x3f75_536b, 0x3a57_0400, 0x3e92_4d7d], [0x47b9_0fa9, 0x4795_b38c, 0x46b8_4d28]),
        ([0xc2cf_46bb, 0x4255_3ac6, 0x42fe_1c58, 0x3ac4_b394, 0x3f75_5283, 0x3aa8_e800, 0x3e92_530c], [0x47b9_0fa9, 0x4795_b38c, 0x46b8_4d28]),
        ([0xc2cf_46b1, 0x4255_3905, 0x42fe_1c39, 0x3afe_b6a4, 0x3f75_4fbb, 0x3ae8_5c00, 0x3e92_6500], [0x47b9_0fb1, 0x4795_b3a6, 0x46b8_4cd5]),
        ([0xc2cf_46a4, 0x4255_3704, 0x42fe_1c38, 0x3b17_35fd, 0x3f75_4b65, 0x3b12_5eff, 0x3e92_8145], [0x47b9_0f9c, 0x4795_b39a, 0x46b8_4cbf]),
        ([0xc2cf_4698, 0x4255_358f, 0x42fe_1c40, 0x3b2b_e586, 0x3f75_465b, 0x3b2f_44ff, 0x3e92_a22e], [0x47b9_0f98, 0x4795_b380, 0x46b8_4d16]),
        ([0xc2cf_4648, 0x4255_3405, 0x42fe_1c7c, 0x3b3e_f7ec, 0x3f75_42e6, 0x3b4b_8700, 0x3e92_b85c], [0x47b9_0fa8, 0x4795_b39a, 0x46b8_4cf5]),
        ([0xc2cf_4618, 0x4255_32fe, 0x42fe_1ca7, 0x3b4d_0d01, 0x3f75_3e6b, 0x3b64_a180, 0x3e92_d56e], [0x47b9_0fa8, 0x4795_b39a, 0x46b8_4cf5]),
        ([0xc2cf_45fc, 0x4255_31f0, 0x42fe_1ccb, 0x3b58_9141, 0x3f75_393b, 0x3b7a_dc7e, 0x3e92_f737], [0x47b9_0faf, 0x4795_b3a5, 0x46b8_4cdf]),
        ([0xc2cf_45ee, 0x4255_3128, 0x42fe_1ce7, 0x3b62_5a4d, 0x3f75_33b9, 0x3b87_39bf, 0x3e93_1b31], [0x47b9_0fa0, 0x4795_b398, 0x46b8_4cd0]),
        ([0xc2cf_45e7, 0x4255_3069, 0x42fe_1d00, 0x3b6a_bb01, 0x3f75_2dfc, 0x3b8f_ac40, 0x3e93_40be], [0x47b9_0faa, 0x4795_b3a2, 0x46b8_4cd8]),
    ];
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let e = crane_at_spawn(w);
    crate::item_physics::physx::cars_before_fixed_update(w);
    assert!(cars::state(w, e).is_some(), "not in the scene");
    let (mut got, mut vanilla) = (Vec::new(), Vec::new());
    for (step, (pose, tensor)) in (1u32..).zip(STEPS) {
        w.get_mut::<crate::vehicle::Vehicle>(e).unwrap().animator_steps = step;
        crate::vehicle::crane_body::write_animator_nodes(w);
        place(w, e, pose);
        crate::vehicle::crane_body::pose_bones(w);
        let mut body = w.get::<Engine>(e).unwrap().0.car.body.clone();
        body.update_mass_distribution().unwrap();
        let i = body.inertia();
        got.push([i.x, i.y, i.z].map(|v| format!("{:08x}", v.to_bits())));
        vanilla.push(tensor.map(|v| format!("{v:08x}")));
    }
    assert_eq!(got, vanilla);
}

/// The actor before its first step where vanilla's is: its mass rounds move it off the Transform by 0.4 mm
/// (tools/tap VehicleStepTap, det-critters' MagnetCrane 22170).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_crane_starts_where_its_mass_rounds_leave_it() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let e = crane_at_spawn(w);
    let body = &w.get::<Engine>(e).unwrap().0.car.body;
    let (b, i) = (body.body2world, body.inertia());
    assert_eq!(body.shapes.len(), 40);
    assert_eq!([i.x, i.y, i.z].map(f32::to_bits), [0x4794_2a54, 0x4697_bc8d, 0x4771_d6ac]);
    let got = [b.q.x, b.q.y, b.q.z, b.q.w, b.p.x, b.p.y, b.p.z].map(f32::to_bits);
    let vanilla = [0x3deb_a164, 0x3f6a_c55a, 0xbe98_cf61, 0x3e73_c3e0, 0xc2cf_4687, 0x4258_456b, 0x42fe_1dc4];
    assert_eq!(got, vanilla, "{got:08x?}");
}

/// A sidecar bike holds what vanilla's does (tap cids.txt): its root's wheels, its hinge body's and the hinge between
/// both. The crane's second block of wheels is solved beside them.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_sidecar_bike_holds_its_two_bodies_constraints() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of("assets/content/vehicles/bikes/motorbike_sidecar.prefab").unwrap();
    let ground = crate::world::terrain_meta_maps::height_map(w).unwrap().height(0.0, 0.0);
    crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, ground, 0.0), Vec3::ZERO).unwrap();
    for i in 1..10 {
        sim.step(Duration::from_millis(16) * i, Vec::new());
    }
    let held: Vec<_> = sim.world().non_send::<crate::item_physics::physx::Scene>().world.constraints().iter().map(|c| c.bodies).collect();
    let hinge = held.iter().find(|b| b[1].is_some()).unwrap_or_else(|| panic!("no hinge: {held:?}"));
    for body in hinge {
        assert_eq!(held.iter().filter(|b| **b == [*body, None]).count(), 1, "one block of wheels each: {held:?}");
    }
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
