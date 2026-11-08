//! BallistaGun's rider collider (on while mounted, following the gun's yaw, gone on kill) and
//! `IsSeatClipping` (the mount gate and ServerTick's dismount).

use std::time::Duration;

use rsf_physics::{Collider, Geom, QueryFilter, Vec3 as PVec3, layers::bit, v3};
use serde_json::{Value, json};

use super::ballista_fixture::*;
use super::damage_fixture::player;
use crate::entity::colliders::ToggledCollider;
use crate::math::Vec3;
use crate::math::unity as u;
use crate::physics::Physics;

/// `Yaw/MountAnchor/ServerPlayerCollider` in prefab space (the dump's `center`).
const COLLIDER: PVec3 = v3(0.0, 0.775, -0.77);
/// The test's `eyePositionOverride` node, under the mount anchor.
const EYE: [f32; 3] = [0.0, 1.5, 0.0];

fn phys(b: &Bal) -> Physics {
    b.h.sim.world().resource::<Physics>().clone()
}

/// The owner of a downward ray's hit on the collider's layer through `at`.
fn hit_owner(b: &Bal, at: PVec3) -> Option<u64> {
    let filter = QueryFilter { mask: bit(15), ignore_owner: None };
    phys(b).world.raycast(at + v3(0.0, 3.0, 0.0), v3(0.0, -1.0, 0.0), 5.0, &filter).map(|h| h.owner)
}

fn dismount(b: &mut Bal) {
    let p = player(&b.h, 1);
    crate::vehicle::dismount::dismount_player(b.h.sim.world_mut(), p, b.gun, None);
}

#[test]
fn the_rider_collider_is_there_only_while_mounted() {
    let mut b = Bal::new();
    let at = PVec3::from(b.at) + COLLIDER;
    assert_eq!(hit_owner(&b, at), None);
    b.mount();
    assert!(b.mounted());
    assert_eq!(hit_owner(&b, at), Some(b.gun_id));
    dismount(&mut b);
    assert_eq!(hit_owner(&b, at), None);
    assert!(b.h.sim.world().get::<ToggledCollider>(b.gun).is_none());
}

#[test]
fn the_rider_collider_turns_with_the_gun_and_goes_with_it() {
    let mut b = Bal::new();
    b.mount();
    b.tick(Vec3::new(120.0, 0.0, 0.0), 0);
    b.run(100);
    let root = b.state().pose.root;
    assert!(u::angle_v(u::rotate(root, u::FORWARD), u::FORWARD) > 20.0, "the gun did not turn");
    let h = b.h.sim.world().get::<ToggledCollider>(b.gun).unwrap().0;
    let Some(Collider { geom: Geom::Capsule { a, b: top, radius, .. }, .. }) = phys(&b).world.dynamic(h) else {
        panic!("no capsule");
    };
    let want = PVec3::from(b.at) + u::rotate(root, COLLIDER);
    assert!(((a + top) * 0.5 - want).abs().max_element() < 1e-4, "{a:?}..{top:?} vs {want:?}");
    assert_eq!(radius, 0.45);
    let n = phys(&b).world.dynamic_count();
    crate::entity::kill::kill(b.h.sim.world_mut(), b.gun);
    assert!(phys(&b).world.dynamic(h).is_none());
    assert!(phys(&b).world.dynamic_count() < n);
}

/// The gun with seat clipping on and an eye node `EYE` above its mount anchor.
fn clipping_gun() -> Bal {
    Bal::with_fixture(
        |d| {
            let f = &mut d["entities"][0]["fields"];
            f["clippingAndVisChecks"] = json!(true);
            f["clippingCheckRadius"] = json!(0.2);
            f["clippingChecksLocation"] = json!("HeadOnly");
            let comps = d["components"][0]["components"].as_array_mut().unwrap();
            let nodes = comps.iter_mut().find(|c| c["$type"] == "BallistaNodes").unwrap();
            let p = |x: f32| json!(x);
            nodes["nodes"].as_array_mut().unwrap().push(json!({
                "path": "Yaw/MountAnchor/eyePos", "parent": "Yaw/MountAnchor",
                "localPosition": {"x": p(EYE[0]), "y": p(EYE[1]), "z": p(EYE[2])},
                "localRotation": {"x": 0.0, "y": 0.0, "z": 0.0, "w": 1.0},
                "localScale": {"x": 1.0, "y": 1.0, "z": 1.0},
            }));
            nodes["transforms"]["eyePositionOverride"] = Value::from("Yaw/MountAnchor/eyePos");
        },
        true,
    )
}

/// A Default-layer box around the eye.
fn block_eye(b: &Bal) {
    let eye = PVec3::from(b.at) + v3(0.0, ANCHOR_Y, -0.883) + v3(EYE[0], EYE[1], EYE[2]);
    let geom = Geom::Box(rsf_physics::Obb { center: eye, rotation: rsf_physics::Quat::IDENTITY, half: v3(0.1, 0.1, 0.1) });
    phys(b).world.add_dynamic(Collider { geom, layer: 0, owner: 0 });
}

#[test]
fn a_clipping_seat_refuses_the_mount() {
    let mut b = clipping_gun();
    block_eye(&b);
    b.mount();
    assert!(!b.mounted());
}

#[test]
fn an_ownerless_gun_dismounts_a_rider_whose_seat_starts_clipping() {
    let mut b = clipping_gun();
    b.mount();
    b.h.advance(Duration::from_millis(100));
    assert!(b.mounted());
    block_eye(&b);
    // ServerTick's first run is up to 1 s after spawn.
    b.run(80);
    assert!(!b.mounted());
}
