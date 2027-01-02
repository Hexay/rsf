//! What waits for a map's navmesh while it is baked. Needs what `livestock_live` needs; its saved navmesh is held
//! back (`set_built(false)`) as the bake holds its own. And who builds the tiles asked for later.

use rsf_nav::NavMesh;
use rsf_nav::build::params::Bounds;

use super::harness::Harness;
use super::livestock_live::{BARE, COW, FRAME, spawn, world, world_with};
use crate::deep_sea_nav::waiting_for_nav_mesh;
use crate::entity::Transform;
use crate::math::Vec3;
use crate::npc::navbuild::queue::{NavRequests, TileBuilder};
use crate::npc::navbuild::shared;

/// A running server on a loaded navmesh, its boot's tiles behind it, and that navmesh.
fn running(sync: bool) -> Option<(Harness, NavMesh)> {
    let mut h = world_with(|c| {
        c.ai.npc_live = true;
        c.ai.navtiles_sync = sync;
    })?;
    h.sim.world_mut().resource_mut::<crate::persist::Persist>().host_date = true;
    for _ in 0..4000 {
        h.advance(FRAME);
        if h.sim.world_mut().resource_mut::<TileBuilder>().is_idle() {
            let nav = shared::of(h.sim.world(), None, None)?;
            return Some((h, nav));
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the boot's tiles never landed");
}

/// Asks for the tiles of 60 m round BARE, as a spawn there does, and runs the frame it falls in.
fn ask(h: &mut Harness) {
    let all = Bounds::new([BARE.0, 0.0, BARE.1], [60.0, 1000.0, 60.0]);
    h.sim.world_mut().resource_mut::<NavRequests>().0.push(all);
    h.advance(FRAME);
}

#[test]
fn a_running_server_builds_tiles_beside_the_game() {
    let Some((mut h, nav)) = running(false) else { return };
    let before = nav.data_version();
    ask(&mut h);
    assert_eq!(nav.data_version(), before, "the frame that asked for the tiles built them itself");
    for _ in 0..2000 {
        h.advance(FRAME);
        if nav.data_version() >= before + 25 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("only {} tiles landed", nav.data_version() - before);
}

#[test]
fn a_lockstep_run_builds_tiles_in_the_frame() {
    let Some((mut h, nav)) = running(true) else { return };
    let before = nav.data_version();
    ask(&mut h);
    assert!(nav.data_version() >= before + 25, "{} tiles landed", nav.data_version() - before);
}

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
