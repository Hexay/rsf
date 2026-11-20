use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};
use rsf_server::events::heli::parent::*;
use rsf_server::events::heli::PatrolHeli;
use rsf_server::math::unity::transform::{self, Local};

fn q(b: [u32; 4]) -> Quat {
    rsf_physics::quat(f32::from_bits(b[0]), f32::from_bits(b[1]), f32::from_bits(b[2]), f32::from_bits(b[3]))
}

fn bits(q: Quat) -> [u32; 4] {
    [q.x.to_bits(), q.y.to_bits(), q.z.to_bits(), q.w.to_bits()]
}

/// Vanilla h1 under the swing bridge (out/events20/heli-full2, f5550–f5551).
#[test]
fn rotation_round_trips_like_vanilla() {
    let frame = Local { position: PVec3::ZERO, rotation: q([0, 0x3d1c69ff, 0, 0x3f7fd033]), scale: PVec3::ONE };
    let mut h = PatrolHeli::new(PVec3::ZERO, 0.0, 0.0, 1.0);
    h.rot = q([0, 0x3f6abec5, 0, 0x3ecc42f6]);
    let local = transform::local_for_world(&[frame, transform::local(PVec3::ZERO, Quat::IDENTITY)], h.rot);
    assert_eq!(bits(local), [0x8000_0000, 0x3f66ac85, 0x8000_0000, 0x3ede0a80], "SetParent's localRotation");
    h.parent = Some(HeliParent { host: Entity::PLACEHOLDER, frame, local: Local { position: PVec3::ZERO, rotation: local, scale: PVec3::ONE } });
    h.rot = transform::world_rotation(&h.parent.unwrap().chain());
    assert_eq!(bits(h.rot), [0x8000_0000, 0x3f6abec6, 0x8000_0000, 0x3ecc42f6], "read back");
    set_rotation(&mut h, q([0, 0x3f6abec6, 0, 0x3ecc42f6]));
    assert_eq!(bits(h.parent.unwrap().local.rotation), [0x8000_0000, 0x3f66ac86, 0x8000_0000, 0x3ede0a80], "set local");
    assert_eq!(bits(h.rot), [0x8000_0000, 0x3f6abec7, 0x8000_0000, 0x3ecc42f6], "set read back");
}
