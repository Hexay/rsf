//! The default navmesh's users walk one native copy: what one changes, the others see (`navbuild::shared`).

use std::path::PathBuf;

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_server::ServerConfig;
use rsf_server::npc::navbuild::shared;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// `None` without the install and a saved navmesh.
fn world(own: bool) -> Option<World> {
    let lib: PathBuf = format!("{ROOT}/../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so").into();
    let nav: PathBuf = format!("{ROOT}/out/vectors/navbuild-e30/start.navmesh").into();
    if !lib.is_file() || !nav.is_file() {
        return None;
    }
    let mut cfg = ServerConfig::new("x.map");
    (cfg.ai.navmesh_own, cfg.ai.rustnative, cfg.ai.navmesh) = (own, Some(lib), Some(nav));
    let mut w = World::new();
    w.insert_resource(cfg);
    Some(w)
}

fn open(w: &World) -> NavMesh {
    shared::of(w, None, None).unwrap()
}

/// Whether `second` loses the tile `first` drops, and learns of it.
fn sees_the_others_change(w: &World) -> bool {
    let (mut first, second) = (open(w), open(w));
    let grid = rsf_nav::build::params::Grid::new(first.payload.unwrap());
    let n = grid.p.tile_num;
    let found = |m: &NavMesh, t: [i32; 2]| {
        let b = grid.tile_bounds(t[0], t[1]);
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
    let Some(w) = world(false) else { return };
    assert!(sees_the_others_change(&w), "each user has its own copy");
}

#[test]
fn a_replay_keeps_a_copy_per_user() {
    let Some(w) = world(true) else { return };
    assert!(!sees_the_others_change(&w));
}

#[test]
fn a_replay_can_say_so() {
    let args = ["+rsf.map", "x.map", "+rsf.navmesh.own", "1"].map(String::from);
    assert!(ServerConfig::from_args(args).unwrap().ai.navmesh_own);
}

/// A second world loads afresh: the first one's changes are not its.
#[test]
fn worlds_share_nothing() {
    let (Some(a), Some(b)) = (world(false), world(false)) else { return };
    open(&a).remove_tile(0, 0);
    assert_eq!(open(&b).change_version(), 0);
}
