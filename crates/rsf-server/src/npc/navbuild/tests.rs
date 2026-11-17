//! `cargo test … navbuild_statics -- --ignored --nocapture`: the tiles vanilla landed in
//! out/vectors/npcw7 up to det frame `RSF_NAVBUILD_FRAMES` (100) rebuilt from terrain + map statics
//! alone (no entities), byte compare.

use base64::Engine;
use rsf_nav::NavMesh;
use rsf_nav::build::params::Grid;
use rsf_nav::build::tile::{Knobs, Source};

use super::statics::{self, Mesh};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Detour header words: (polys, verts, detail verts, detail tris, bmin y, bmax y).
pub fn header(d: &[u8]) -> (i32, i32, i32, i32, f32, f32) {
    let w = |o: usize| i32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    let f = |o: usize| f32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    (w(24), w(28), w(40), w(44), f(76), f(88))
}

#[test]
#[ignore]
fn navbuild_statics() {
    let out = format!("{ROOT}/out");
    let lib_path = format!("{ROOT}/../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so");
    let nav = NavMesh::load(lib_path.as_ref(), format!("{out}/vectors/npcw7/start.navmesh").as_ref(), 1).unwrap();
    let grid = Grid::new(nav.payload.unwrap());
    eprintln!("payload {:?}", grid.p);
    let map = crate::physics::parse_map(format!("{out}/m2-26139947/proceduralmap.1000.12345.289.map").as_ref()).unwrap();
    let lib = rsf_physics::library::ColliderLibrary::load(format!("{ROOT}/{}", crate::config::DEFAULT_COLLIDERS).as_ref()).unwrap();
    let prefabs = crate::truth::load(format!("{ROOT}/{}", crate::config::DEFAULT_TRUTH).as_ref()).ok().map(|t| t.prefabs);
    let tree = |id: u32| {
        prefabs.as_ref().and_then(|p| p.get(id)).is_some_and(|i| i.chain.iter().any(|c| c == "TreeEntity") && i.type_name != "VineSwingingTree")
    };
    let idx = statics::index(&map, &lib, tree);
    let items = &idx.items;
    let meshes: Vec<Mesh<'_>> = lib.meshes().iter().map(|m| Mesh(m)).collect();
    let terrain = super::TerrainLayers::from_map(&map).unwrap();
    eprintln!("{} static items", items.len());
    let text = std::fs::read_to_string(format!("{out}/vectors/npcw7/navtiles.jsonl")).unwrap();
    let max_frame: u64 = std::env::var("RSF_NAVBUILD_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    let (mut equal, mut total, mut shown) = (0, 0, 0);
    for r in rsf_nav::replay::records(&text).iter().filter(|r| r.name == "AddTile" && r.frame.is_some_and(|f| f <= max_frame)) {
        let (tx, ty) = (r.v["tx"].as_i64().unwrap() as i32, r.v["ty"].as_i64().unwrap() as i32);
        let want = base64::engine::general_purpose::STANDARD.decode(r.v["data"].as_str().unwrap()).unwrap();
        let bounds = grid.expand(grid.tile_bounds(tx, ty));
        let aabb = (bounds.min(), bounds.max());
        let found: Vec<_> = items.iter().filter(|i| statics::overlaps(&i.aabb, &aabb)).collect();
        let hi = found.iter().any(|i| i.kind == statics::Kind::HiRes) || idx.in_tunnel(&aabb);
        let srcs: Vec<Source<'_>> = found.iter().filter_map(|i| Some(Source { shape: i.shape(&meshes)?, transform: i.m, force_unwalkable: false })).collect();
        let want_cs = 1.0 / f32::from_le_bytes(want[96..100].try_into().unwrap());
        let vanilla_hi = (want_cs - grid.p.params_hi.cell_size).abs() < 1e-4;
        let params = if vanilla_hi { grid.p.params_hi } else { grid.p.params };
        let got = nav.build_tile(&grid, &params, tx, ty, Some(&terrain.terrain()), &srcs, &[], Knobs::default());
        total += 1;
        match got {
            Ok(g) if g == want => equal += 1,
            g => {
                if shown < 25 {
                    shown += 1;
                    let gh = g.as_ref().map(|g| header(g)).map_err(|e| *e);
                    eprintln!("f{} ({tx},{ty}) hi ours {hi} vanilla {vanilla_hi} srcs {}: ours {gh:?} len {:?}, vanilla {:?} len {}", r.frame.unwrap(), srcs.len(), g.as_ref().map(Vec::len).ok(), header(&want), want.len());
                }
            }
        }
    }
    eprintln!("navbuild statics: {equal}/{total} tiles byte-equal");
}
