//! What waits for a map's navmesh while it is baked. Needs what `livestock_live` needs; its saved navmesh is held
//! back (`set_built(false)`) as the bake holds its own.

use super::livestock_live::{BARE, COW, FRAME, spawn, world};
use crate::deep_sea_nav::waiting_for_nav_mesh;
use crate::entity::Transform;
use crate::math::Vec3;
use crate::npc::navbuild::shared;

#[test]
fn livestock_wait_for_the_navmesh_and_live() {
    let Some(mut h) = world() else { return };
    let nav = shared::of(h.sim.world(), None, None).unwrap();
    nav.set_built(false);
    let cows: Vec<_> = (0..6i16).map(|i| spawn(h.sim.world_mut(), COW, (BARE.0 - 4.0 * f32::from(i), BARE.1))).collect();
    let at = |h: &super::harness::Harness| cows.iter().map(|&e| h.sim.world().get::<Transform>(e).map(|t| (t.position.x, t.position.z))).collect::<Vec<_>>();
    let start = at(&h);
    (0..1800).for_each(|_| drop(h.advance(FRAME)));
    assert_eq!(at(&h), start, "they died or walked on a navmesh not built yet");
    nav.set_built(true);
    (0..1800).for_each(|_| drop(h.advance(FRAME)));
    let after = at(&h);
    assert!(after.iter().all(Option::is_some), "stranded: {after:?}");
    assert!(after.iter().zip(&start).any(|(a, b)| a != b), "none left its place");
}

#[test]
fn npc_spawners_wait_for_the_navmesh() {
    let Some(h) = world() else { return };
    let w = h.sim.world();
    let nav = shared::of(w, None, None).unwrap();
    let at = Vec3::new(BARE.0, 10.0, BARE.1);
    assert!(!waiting_for_nav_mesh(w, at));
    nav.set_built(false);
    assert!(waiting_for_nav_mesh(w, at), "an NPC spawned now would stand on no navmesh");
    nav.set_built(true);
    assert!(!waiting_for_nav_mesh(w, at));
}
