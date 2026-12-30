//! Vanilla's prefabs whose flags switch solids, on the dumped map: what rays from above meet with the flag off and on.
//! `RSF_WORLD_COLLIDERS` names a library with its `.togl`.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, v3};

use crate::base::flags::{self, ON, RESERVED3};
use crate::entity::spawn::create_entity;
use crate::math::Vec3;
use crate::physics::Physics;

const AT: Vec3 = Vec3 { x: -243.0, y: 60.0, z: 444.0 };

/// The hits of a grid of rays down through 3 x 3 m around `AT`, over every layer.
fn silhouette(w: &World) -> Vec<Option<u32>> {
    let filter = QueryFilter::mask(!0);
    let from = |i: i32| v3(AT.x + (i % 30 - 15) as f32 * 0.1, AT.y + 3.0, AT.z + (i / 30 - 15) as f32 * 0.1);
    (0..900).map(|i| w.resource::<Physics>().world.raycast(from(i), v3(0.0, -1.0, 0.0), 6.0, &filter).map(|h| h.distance.to_bits())).collect()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947 with its .togl"]
fn flags_switch_the_solids_of_vanillas_prefabs() {
    let mut sim = super::player_water::boot();
    let w = sim.world_mut();
    let mut same = Vec::new();
    for (path, flag) in [
        ("assets/prefabs/deployable/bbq/bbq.deployed.prefab", ON),
        ("assets/prefabs/deployable/easel_deployable/easel.deployed.prefab", RESERVED3),
    ] {
        let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap();
        let e = create_entity(w, prefab, AT, Vec3::ZERO).unwrap();
        flags::set(w, e, flag, false);
        let off = silhouette(w);
        flags::set(w, e, flag, true);
        let on = silhouette(w);
        flags::set(w, e, flag, false);
        assert!(on.iter().chain(&off).any(Option::is_some), "{path} stands there");
        assert_eq!(silhouette(w), off, "{path}: off again");
        if on == off {
            same.push(path);
        }
        crate::entity::kill::kill(w, e);
    }
    assert!(same.is_empty(), "the flag switches nothing on {same:?}");
}
