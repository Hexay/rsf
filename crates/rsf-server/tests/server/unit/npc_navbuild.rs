//! `cargo test … navbuild_statics -- --ignored --nocapture`: the tiles vanilla landed in
//! out/vectors/navbuild-e30 (docs/net/PROBES.md § World check) up to det frame `RSF_NAVBUILD_FRAMES` (100) rebuilt from terrain + map statics
//! alone (no entities), byte compare.

use base64::Engine;
use rsf_nav::NavMesh;
use rsf_nav::build::params::Grid;
use rsf_nav::build::tile::{Knobs, Source};

use rsf_server::npc::navbuild::statics::{self, Mesh};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Detour header words: (polys, verts, detail verts, detail tris, bmin y, bmax y).
pub fn header(d: &[u8]) -> (i32, i32, i32, i32, f32, f32) {
    let w = |o: usize| i32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    let f = |o: usize| f32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    (w(24), w(28), w(40), w(44), f(76), f(88))
}

/// The saved root entity with colliders nearest to the tile's box: metres along the ground, prefab.
fn nearest(saved: &crate::world::sav::SavFile, lib: &rsf_physics::library::ColliderLibrary, tile: &([f32; 3], [f32; 3])) -> Option<(f32, u32)> {
    let away = |p: f32, i: usize| (tile.0[i] - p).max(p - tile.1[i]).max(0.0);
    let roots = saved.entities.iter().filter(|r| r.parent.is_none());
    roots
        .filter_map(|r| Some((&r.base_entity.as_deref()?.pos, r.base_networkable.as_deref()?.prefab_id)))
        .filter(|(_, id)| lib.prefab(*id).is_some_and(|p| !p.is_empty()))
        .map(|(p, id)| (away(p.x, 0).hypot(away(p.z, 2)), id))
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

#[test]
#[ignore]
fn navbuild_statics() {
    let out = format!("{ROOT}/out");
    let lib_path = format!("{ROOT}/../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so");
    let nav = NavMesh::load(lib_path.as_ref(), format!("{out}/vectors/navbuild-e30/start.navmesh").as_ref(), 1).unwrap();
    let grid = Grid::new(nav.payload.unwrap());
    eprintln!("payload {:?}", grid.p);
    let map = crate::physics::parse_map(format!("{out}/m2-26139947/proceduralmap.1000.12345.289.map").as_ref()).unwrap();
    let lib = rsf_physics::library::ColliderLibrary::load(format!("{ROOT}/{}", crate::config::DEFAULT_COLLIDERS).as_ref()).unwrap();
    let prefabs = crate::truth::load(format!("{ROOT}/{}", crate::config::DEFAULT_TRUTH).as_ref()).ok().map(|t| t.prefabs);
    let tree = |id: u32| {
        prefabs.as_ref().and_then(|p| p.get(id)).is_some_and(|i| i.chain.iter().any(|c| c == "TreeEntity") && i.type_name != "VineSwingingTree")
    };
    let idx = statics::index(&map, &lib, Default::default(), tree);
    let items = &idx.items;
    let meshes: Vec<Mesh<'_>> = lib.meshes().iter().map(|m| Mesh(m)).collect();
    let terrain = rsf_server::npc::navbuild::TerrainLayers::from_map(&map).unwrap();
    eprintln!("{} static items", items.len());
    let saved = crate::world::sav::load(format!("{out}/vectors/navbuild-e30/det-end.sav").as_ref()).unwrap();
    let text = std::fs::read_to_string(format!("{out}/vectors/navbuild-e30/navtiles.jsonl")).unwrap();
    let max_frame: u64 = std::env::var("RSF_NAVBUILD_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    let (mut equal, mut total, mut shown) = (0, 0, 0);
    for r in rsf_nav::replay::records(&text).iter().filter(|r| r.name == "AddTile" && r.frame.is_none_or(|f| f <= max_frame)) {
        let (tx, ty) = (r.v["tx"].as_i64().unwrap() as i32, r.v["ty"].as_i64().unwrap() as i32);
        let want = base64::engine::general_purpose::STANDARD.decode(r.v["data"].as_str().unwrap()).unwrap();
        let bounds = grid.expand(grid.tile_bounds(tx, ty));
        let aabb = (bounds.min(), bounds.max());
        let found: Vec<_> = items.iter().filter(|i| statics::overlaps(&i.aabb, &aabb)).collect();
        let hi = found.iter().any(|i| i.hi_res) || idx.in_tunnel(&aabb);
        let srcs: Vec<Source<'_>> = found.iter().filter(|i| !i.hi_res).filter_map(|i| Some(Source { shape: i.shape(&meshes)?, transform: i.m, force_unwalkable: false })).collect();
        let want_cs = 1.0 / f32::from_le_bytes(want[96..100].try_into().unwrap());
        let vanilla_hi = (want_cs - grid.p.params_hi.cell_size).abs() < 1e-4;
        let params = if vanilla_hi { grid.p.params_hi } else { grid.p.params };
        let got = nav.build_tile(&grid, &params, tx, ty, Some(&terrain.terrain(None)), &srcs, &[], Knobs::default());
        total += 1;
        let near = nearest(&saved, &lib, &aabb);
        match got {
            Ok(g) if g == want => {
                equal += 1;
                eprintln!("equal ({tx},{ty}) nearest {near:?}");
            }
            g => {
                eprintln!("differs ({tx},{ty}) nearest {near:?}");
                if shown < 25 {
                    shown += 1;
                    let gh = g.as_ref().map(|g| header(g)).map_err(|e| *e);
                    eprintln!("f{:?} ({tx},{ty}) hi ours {hi} vanilla {vanilla_hi} srcs {}: ours {gh:?} len {:?}, vanilla {:?} len {}", r.frame, srcs.len(), g.as_ref().map(Vec::len).ok(), header(&want), want.len());
                }
            }
        }
    }
    eprintln!("navbuild statics: {equal}/{total} tiles byte-equal");
}

/// `ExtractTerrainGeometry` against the leading terrain vertices of every vanilla geo dump in
/// `RSF_NAVGEO_VANILLA` (default out/vectors/navbuild-e30/geo).
#[test]
#[ignore]
fn navbuild_terrain() {
    let out = format!("{ROOT}/out");
    let dir = std::env::var("RSF_NAVGEO_VANILLA").unwrap_or_else(|_| format!("{out}/vectors/navbuild-e30/geo"));
    let map = crate::physics::parse_map(format!("{out}/m2-26139947/proceduralmap.1000.12345.289.map").as_ref()).unwrap();
    let layers = rsf_server::npc::navbuild::TerrainLayers::from_map(&map).unwrap();
    let t = layers.terrain(None);
    let lib_path = format!("{ROOT}/../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so");
    let nav = NavMesh::load(lib_path.as_ref(), format!("{out}/vectors/navbuild-e30/start.navmesh").as_ref(), 1).unwrap();
    let grid = Grid::new(nav.payload.unwrap());
    let (mut files, mut bad_files, mut verts, mut bad) = (0, 0, 0, 0);
    for e in std::fs::read_dir(&dir).unwrap() {
        let g = rsf_nav::build::geo::read(&std::fs::read(e.unwrap().path()).unwrap()).unwrap();
        let (mut v, mut tr) = (Vec::new(), Vec::new());
        let b = grid.expand(grid.tile_bounds(g.tile.0, g.tile.1));
        let m = b.min();
        rsf_nav::build::terrain::extract(&t.height, &t.meta, &t.alpha, &t.meta, [m[0], 0.0, m[2]], b.size()[0].ceil() as i32, &mut v, &mut tr);
        files += 1;
        let n = v.iter().zip(&g.verts).filter(|(a, b)| a != b).count() + v.len().saturating_sub(g.verts.len());
        verts += v.len();
        bad += n;
        if n > 0 {
            bad_files += 1;
            if bad_files <= 3 {
                for (a, b) in v.iter().zip(&g.verts).filter(|(a, b)| a != b).take(4) {
                    eprintln!("{:?}: ours {a:?} vanilla {b:?} d {:e}", g.tile, b.y - a.y);
                }
            }
        }
    }
    eprintln!("navbuild terrain: {bad_files}/{files} dumps differ, {bad}/{verts} vertices");
    assert_eq!(bad, 0);
}

/// junkpile_e's colliders at vanilla's `RebuildTilesUnder` pose (out/vectors/npc23u probe seq 24826).
#[test]
#[ignore]
fn navbuild_under_bounds() {
    use rsf_physics::{library::Trs, quat, v3};
    let lib = rsf_physics::library::ColliderLibrary::load(format!("{ROOT}/{}", crate::config::DEFAULT_COLLIDERS).as_ref()).unwrap();
    let root = Trs { position: v3(141.2431, 5.0959, 5.775), rotation: quat(0.0, 0.4089, 0.0, -0.9126), scale: v3(1.0, 1.0, 1.0) };
    for p in lib.prefab(2_264_041_007).unwrap_or_default() {
        let i = statics::item(&lib, p, &root);
        eprintln!("layer {} {:?}: {:?}", p.layer, p.shape, i.map(|i| i.aabb));
    }
}
