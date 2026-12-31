//! What is nested in the four ghost ships' prefabs: doors, sofas, chairs and the map marker, as vanilla's save of a deep sea
//! holds them.

use std::collections::BTreeMap;

use super::persist_aboard::{saved, uid};
use super::seats_saved::{HEIGHT, boot, entity, spawn};
use crate::children::parented_children;
use crate::deployable::ctx;
use crate::entity::{Networkable, Transform};
use crate::truth::Prefabs;
use bevy_ecs::prelude::*;

const SHIPS: [(&str, &[(&str, usize)]); 4] = [
    ("ghostship", &[("door.hinged.nms_grey", 3), ("door.hinged.underwater_labs.public", 5), ("sofa_pattern.static", 1)]),
    ("ghostship_b", &[("door.hinged.nms_grey", 5), ("door.hinged.underwater_labs.public", 5), ("sofa_pattern.static", 2)]),
    ("ghostship_c", &[("chair_c.static", 3), ("door.hinged.nms_grey", 1), ("door.hinged.underwater_labs.public", 5)]),
    ("ghostship_d", &[("controlchair.static", 2), ("door.hinged.nms_grey", 4), ("door.hinged.underwater_labs.public", 5)]),
];

fn name(w: &World, e: Entity) -> String {
    let path = &w.resource::<Prefabs>().get(w.get::<Networkable>(e).unwrap().prefab_id).unwrap().path;
    path.rsplit('/').next().unwrap().trim_end_matches(".prefab").to_lowercase()
}

/// The ship's own nested entities, by prefab; what its spawn groups put aboard is none of them.
fn parts(w: &mut World, ship: Entity) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for e in parented_children(w, ship) {
        if ["Door", "BaseMountable"].iter().any(|t| ctx::is(w, e, t)) {
            *out.entry(name(w, e)).or_default() += 1;
        }
    }
    out
}

fn markers(w: &mut World) -> usize {
    let all: Vec<Entity> = w.query_filtered::<Entity, (With<Networkable>, With<Transform>)>().iter(w).collect();
    all.into_iter().filter(|&e| ctx::is(w, e, "GhostShipMapMarker")).count()
}

/// `StabilityEntity.StabilityCheck` runs for doors without a socket too: a static door is grounded.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_nested_door_has_full_stability() {
    let mut sim = boot(None);
    let roots = [
        ("assets/prefabs/misc/ghostships/ghostship_b.prefab", 10),
        ("assets/bundled/prefabs/deepsea/deepsea_floatingcity1.prefab", 5),
    ];
    let ids: Vec<u64> = (0u16..).zip(roots).map(|(i, (path, _))| spawn(sim.world_mut(), path, f32::from(i) * 1000.0)).collect();
    for i in 1..4 {
        sim.step(std::time::Duration::from_millis(50 * i), Vec::new());
    }
    let sav = saved(sim.world());
    let again = boot(Some(saved(sim.world())));
    for (sav, when) in [(&sav, "spawned"), (&saved(again.world()), "restarted")] {
        for (i, (path, at_least)) in roots.into_iter().enumerate() {
            // a city's doors have no parent in the save: what was spawned with a root lies between its id and the next one's
            let next = ids.get(i + 1).copied().unwrap_or(u64::MAX);
            let doors: Vec<(f32, i32)> = sav
                .entities
                .iter()
                .filter(|r| (ids[i]..next).contains(&uid(r)))
                .filter_map(|r| r.stability_entity.as_deref().map(|s| (s.stability, s.distance_from_ground)))
                .collect();
            assert!(doors.len() >= at_least, "{when} {path}: {}", doors.len());
            assert!(doors.iter().all(|&d| d == (1.0, 1)), "{when} {path}: {doors:?}");
        }
    }
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_ghost_ship_has_its_doors_and_seats() {
    let mut sim = boot(None);
    let w = sim.world_mut();
    let at = [0.0, 1000.0, 2000.0, 3000.0];
    let ids: Vec<u64> = SHIPS.iter().zip(at).map(|((n, _), x)| spawn(w, &format!("assets/prefabs/misc/ghostships/{n}.prefab"), x)).collect();
    let wanted: Vec<BTreeMap<String, usize>> = SHIPS.iter().map(|(_, parts)| parts.iter().map(|&(n, k)| (n.to_owned(), k)).collect()).collect();
    let of = |w: &mut World| ids.iter().map(|&id| parts(w, entity(w, id))).collect::<Vec<_>>();
    assert_eq!(of(w), wanted);
    assert_eq!(markers(w), 4);
    let door = parented_children(w, entity(w, ids[0])).into_iter().find(|&e| ctx::is(w, e, "Door")).unwrap();
    assert!((crate::entity::bounds::position(w, door).unwrap().y - HEIGHT).abs() < 20.0, "aboard");

    let mut again = boot(Some(saved(w)));
    let w = again.world_mut();
    assert_eq!(of(w), wanted, "after a restart");
    assert_eq!(markers(w), 4, "unsaved, made again");
    let ship = entity(w, ids[0]);
    crate::entity::kill::kill(w, ship);
    assert_eq!(markers(w), 3, "GhostShip.DoServerDestroy");
}
