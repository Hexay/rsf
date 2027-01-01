//! The default navmesh's users walk one native copy: what one changes, the others see (`navbuild::shared`).

use std::path::{Path, PathBuf};

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_server::ServerConfig;
use rsf_server::npc::navbuild::shared;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn files() -> Option<(PathBuf, PathBuf)> {
    let lib: PathBuf = format!("{ROOT}/../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so").into();
    let nav: PathBuf = format!("{ROOT}/out/vectors/navbuild-e30/start.navmesh").into();
    (lib.is_file() && nav.is_file()).then_some((lib, nav))
}

fn world(own: bool) -> World {
    let mut cfg = ServerConfig::new("x.map");
    cfg.ai.navmesh_own = own;
    let mut w = World::new();
    w.insert_resource(cfg);
    w
}

/// Whether `second` loses the tile `first` drops, and learns of it.
fn sees_the_others_change(w: &World, (lib, nav): (&Path, &Path)) -> bool {
    let (mut first, second): (NavMesh, NavMesh) = (shared::open(w, lib, nav).unwrap(), shared::open(w, lib, nav).unwrap());
    let grid = rsf_nav::build::params::Grid::new(first.payload.unwrap());
    let n = grid.p.tile_num;
    let middle = |t: [i32; 2]| grid.tile_bounds(t[0], t[1]);
    let found = |m: &NavMesh, t: [i32; 2]| {
        let b = middle(t);
        m.sample_position(b.center, [1.0, b.extents[1], 1.0], false, false).is_some()
    };
    let tile = (0..n[0] * n[1]).map(|i| [i % n[0], i / n[0]]).find(|&t| found(&first, t)).unwrap();
    let before = second.change_version();
    assert!(found(&second, tile) && first.remove_tile(tile[0], tile[1]) && !found(&first, tile));
    drop(first);
    let gone = !found(&second, tile);
    assert_eq!(gone, second.change_version() != before);
    gone
}

#[test]
fn one_world_shares_one_navmesh() {
    let Some((lib, nav)) = files() else { return };
    assert!(sees_the_others_change(&world(false), (&lib, &nav)), "each user has its own copy");
}

#[test]
fn a_replay_keeps_a_copy_per_user() {
    let Some((lib, nav)) = files() else { return };
    assert!(!sees_the_others_change(&world(true), (&lib, &nav)));
}

/// A second world loads afresh: the first one's changes are not its.
#[test]
fn worlds_share_nothing() {
    let Some((lib, nav)) = files() else { return };
    let (a, b) = (world(false), world(false));
    let mut x = shared::open(&a, &lib, &nav).unwrap();
    x.remove_tile(0, 0);
    assert_eq!(shared::open(&b, &lib, &nav).unwrap().change_version(), 0);
}
