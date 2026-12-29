//! A finished player boat's inertia tensor against vanilla's: accept-boats-v5b's first boat, its parts at their recorded local poses.

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::{Quat, Vec3, quat, v3};

use super::physx_player_boat::{BOAT, FIXED, HULL, SAIL, WHEEL, WHEEL_YAW, boot, one_scene};
use super::physx_player_boat_drive::{ANCHOR, ENGINE};
use crate::weapons::world_object::Parented;
use crate::item_physics::physx::{PhysxBody, Scene};

const HULLS: [Pose; 4] = [
    ([0x3fc00000, 0x3f000000, 0x348ccde2], [0x80000000, 0xb33bbd2e, 0x80000000, 0x3f800000]),
    ([0x40900000, 0x3efffffc, 0x355334d4], [0xa742b544, 0xbf3504f4, 0x3384c063, 0xbf3504f4]),
    ([0xbfc00000, 0x3efffffc, 0xb48ccde2], [0xb384c063, 0x3f3504f4, 0xa742b544, 0xbf3504f4]),
    ([0xc0900000, 0x3effffef, 0xb55334d4], [0x3404c063, 0xbf3504f4, 0x2750a570, 0x3f3504f4]),
];
const PARTS: [(u32, Pose); 4] = [
    (SAIL, ([0x40900000, 0x3f1c28f4, 0x355334d4], [0x331fe302, 0xbe0e0537, 0x3353f664, 0xbf7d86a2])),
    (WHEEL, ([0x3fc00000, 0x3f1c28f6, 0x348ccde2], [0x80000000, 0x80000000, 0x80000000, 0x3f800000])),
    (ENGINE, ([0xbfc00000, 0x3f1c28f4, 0xb48ccde2], [0x3353f664, 0xbe0e0534, 0x331fe303, 0x3f7d86a3])),
    (ANCHOR, ([0xc0900001, 0x3f19998d, 0x3fbffff9], [0x33bbbd2e, 0xbf800000, 0xb3bbbd2e, 0xb1570760])),
];
/// The fixed step the boat is made in.
const START: u32 = 2;
const TENSOR: [u32; 3] = [0x45413b91, 0x4652f59e, 0x466a4dbe];

/// A Transform's local position and rotation, as bits.
type Pose = ([u32; 3], [u32; 4]);

fn read((p, q): Pose) -> (Vec3, Quat) {
    let ([x, y, z], [a, b, c, d]) = (p.map(f32::from_bits), q.map(f32::from_bits));
    (v3(x, y, z), quat(a, b, c, d))
}

/// `prefab` about where `pose` puts it on a boat at `at`.
fn spawn(w: &mut World, prefab: u32, at: crate::math::Vec3, pose: Pose) -> Entity {
    let (p, _) = read(pose);
    let e = crate::entity::spawn::create_entity(w, prefab, crate::math::Vec3::new(at.x + p.x, at.y + p.y, at.z + p.z), crate::math::Vec3::ZERO).unwrap();
    if prefab == HULL {
        crate::building::skin::update_skin(w, e, true);
    }
    e
}

/// The engine's `fuel_storage` is nested in its prefab: one collider, not the engine's and the entity's.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_boat_with_engine_and_anchor_has_vanillas_tensor() {
    let _lock = one_scene();
    let mut sim = boot();
    // the scene must stand before the sail spawns: a new sail has both its colliders
    for step in 0..=START {
        sim.step(FIXED * step, Vec::new());
    }
    assert!(sim.world().get_non_send::<Scene>().is_some());
    let w = sim.world_mut();
    let at = crate::math::Vec3::new(-901.5, 0.0, -908.0);
    let hulls = HULLS.map(|pose| spawn(w, HULL, at, pose));
    let parts = PARTS.map(|(prefab, pose)| spawn(w, prefab, at, pose));
    let boat = crate::entity::spawn::create_entity(w, BOAT, at, crate::math::Vec3::new(0.0, WHEEL_YAW, 0.0)).unwrap();
    crate::vehicle::player_boat::init(w, boat, &hulls, &parts, v3(6.0, 2.95, 1.5));
    for (e, pose) in hulls.into_iter().zip(HULLS).chain(parts.into_iter().zip(PARTS.map(|(_, pose)| pose))) {
        let mut under = w.get_mut::<Parented>(e).unwrap();
        (under.local_pos, under.local_rot) = read(pose);
    }
    for step in 1..=2 {
        sim.step(FIXED * (START + step), Vec::new());
    }
    let Some(&PhysxBody::Live { id, .. }) = sim.world().get::<PhysxBody>(boat) else { panic!("not in the scene") };
    let ours = sim.world().non_send::<Scene>().world.mass_frame(id).inertia;
    assert_eq!(ours.map(f32::to_bits), TENSOR, "{ours:?}, vanilla's {:?}", TENSOR.map(f32::from_bits));
}
