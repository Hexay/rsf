//! A live outpost sentry (real map, prefabs and colliders, no recording) and who it shoots at.

use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::autoturret::Brain;
use crate::math::Vec3;

const SENTRY: &str = "assets/content/props/sentry_scientists/sentry.scientist.static.prefab";
const SCARECROW: &str = "assets/prefabs/npc/scarecrow/scarecrow.prefab";
const OTHERS: [&str; 3] = [
    "assets/rust.ai/agents/npcplayer/humannpc/scientist/scientistnpc_roam.prefab",
    "assets/rust.ai/agents/bear/bear.prefab",
    "assets/rust.ai/agents/stag/stag.prefab",
];

fn put(w: &mut World, path: &str, x: f32, z: f32) -> Entity {
    let y = w.resource::<crate::world::WorldInfo>().height.height(x, z);
    let id = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
    crate::entity::spawn::create_entity(w, id, Vec3::new(x, y, z), Vec3::ZERO).expect(path)
}

/// Who a fresh sentry takes within 4 s with one `path` 7 m from it.
fn taken(path: &str) -> (Entity, Option<Entity>) {
    let mut sim = super::player_water::boot();
    let w = sim.world_mut();
    let sentry = put(w, SENTRY, 0.0, 0.0);
    let npc = put(w, path, 0.0, 7.0);
    let mut target = None;
    for k in 1..=80 {
        sim.step(Duration::from_millis(50) * k, Vec::new());
        target = target.or(sim.world().get::<Brain>(sentry).expect("a sentry's brain").target);
    }
    let w = sim.world();
    println!("{path}: online {} alive {} npc {} colliders {} target {target:?}", crate::autoturret::scan::is_online(w, sentry), crate::clocks::sentry::scan::alive(w, npc), crate::npc::is(w, npc), w.get::<crate::entity::colliders::EntityColliders>(npc).is_some());
    (npc, target)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_sentry_takes_a_scarecrow_in_range() {
    let (npc, target) = taken(SCARECROW);
    assert_eq!(target, Some(npc));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_sentry_leaves_scientists_and_animals_alone() {
    for path in OTHERS {
        assert_eq!(taken(path).1, None, "{path}");
    }
}
