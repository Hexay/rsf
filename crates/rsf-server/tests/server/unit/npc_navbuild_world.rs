//! `RSF_NAV_MAP=<.map> [RSF_NAV_SHORE=<shore.bin dir>] [RSF_NAV_STEP=n] cargo test … navbuild_world -- --ignored --nocapture`: what the whole
//! default navmesh of a map costs: terrain + map statics (no entities), every `n`th tile, `RSF_NAV_THREADS` (4) workers.

use std::path::PathBuf;
use std::time::Instant;

use rsf_nav::NavMesh;
use rsf_nav::build::params::{Bounds, BuildParams, Grid, Payload};
use rsf_nav::build::tile::{Knobs, Source};
use rsf_server::npc::navbuild::statics::{self, Mesh};
use rsf_server::npc::navbuild::{collect, overlap};
use rsf_vehicle::shore::Shore;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// A tile, its collecting and building ms, whether it is fine, its data.
type Built = ([i32; 2], f64, f64, bool, Option<Vec<u8>>);

/// The dumped navmeshes' own (`out/nav`), `CurrentNavmeshBounds` for the map's size.
fn payload(size: u32) -> Payload {
    let e = size as f32 * 0.5;
    let lo = f32::from_bits;
    let params = BuildParams {
        cell_size: lo(0x3eaa_aaab),
        cell_height: lo(0x3eaa_aaaa),
        agent_height: 2.0,
        agent_radius: 0.5,
        agent_max_climb: 0.75,
        agent_max_slope: 50.0,
        tile_size: 32.0,
        partition_type: 0,
        max_nodes: 2048,
        min_region_size_meters: 5.76,
        filter_low_hanging_obstacles: 1,
        filter_ledge_spans: 1,
        filter_walkable_low_height_spans: 1,
        build_detail_mesh: 1,
    };
    let params_hi = BuildParams {
        cell_size: lo(0x3daa_aaab),
        cell_height: lo(0x3daa_aaac),
        agent_height: 1.7,
        agent_radius: 0.25,
        agent_max_climb: 0.505,
        tile_size: 128.0,
        min_region_size_meters: 1.5,
        ..params
    };
    let n = (size as f32 / (params.tile_size * params.cell_size)).ceil() as i32;
    Payload { version: 6, params, params_hi, bounds: Bounds { center: [0.0; 3], extents: [e, 500.0, e] }, tile_num: [n, n] }
}

fn rss_mb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    s.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap() / 1024
}

fn env(k: &str, or: usize) -> usize {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(or)
}

#[test]
#[ignore = "needs RSF_NAV_MAP"]
fn navbuild_world() {
    let Ok(map_path) = std::env::var("RSF_NAV_MAP").map(PathBuf::from) else {
        eprintln!("skipped: RSF_NAV_MAP is not set");
        return;
    };
    let native = PathBuf::from(format!("{ROOT}/../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so"));
    let map = crate::physics::parse_map(&map_path).unwrap();
    let name = map_path.file_name().unwrap().to_string_lossy().into_owned();
    let mut word = name.split('.').skip(1);
    let (size, seed): (u32, u32) = (word.next().unwrap().parse().unwrap(), word.next().unwrap().parse().unwrap());
    let lib = rsf_physics::library::ColliderLibrary::load(format!("{ROOT}/{}", crate::config::DEFAULT_COLLIDERS).as_ref()).unwrap();
    let grid = Grid::new(payload(size));
    let t = Instant::now();
    let prefabs = crate::truth::load(format!("{ROOT}/{}", crate::config::DEFAULT_TRUTH).as_ref()).unwrap().prefabs;
    let idx = statics::index(&map, &lib, Default::default(), |id| collect::skipped(Some(&prefabs), id));
    let terrain = rsf_server::npc::navbuild::TerrainLayers::from_map(&map).unwrap();
    eprintln!("{size}: {} statics indexed in {:?}", idx.items.len(), t.elapsed());
    let shore = std::env::var("RSF_NAV_SHORE").ok().map(|d| Shore::load_world(d.as_ref(), size, seed).unwrap());
    let far = |t: [i32; 2]| {
        let b = grid.expand(grid.tile_bounds(t[0], t[1]));
        let d = shore.as_ref().map_or(f32::NAN, |s| s.coarse_distance(b.center));
        d.is_finite() && d - b.extents[0].hypot(b.extents[2]) > 100.0 && !idx.in_tunnel(&(b.min(), b.max()))
    };
    let all: Vec<[i32; 2]> = (0..grid.p.tile_num[1]).flat_map(|y| (0..grid.p.tile_num[0]).map(move |x| [x, y])).collect();
    let near: Vec<[i32; 2]> = all.iter().copied().filter(|&t| !far(t)).collect();
    eprintln!("tiles {} culled {} (shore map {})", all.len(), all.len() - near.len(), shore.is_some());

    let (step, threads) = (env("RSF_NAV_STEP", 1), env("RSF_NAV_THREADS", 4));
    let work: Vec<[i32; 2]> = near.iter().copied().step_by(step).collect();
    let before = rss_mb();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wall = Instant::now();
    let done: Vec<Built> =std::thread::scope(|s| {
        let hands: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let nav = NavMesh::empty(&native, grid.p).unwrap();
                    let meshes: Vec<Mesh<'_>> = lib.meshes().iter().map(|m| Mesh(m)).collect();
                    let mut out = Vec::new();
                    while let Some(&[x, y]) = work.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let t = Instant::now();
                        let b = grid.expand(grid.tile_bounds(x, y));
                        let aabb = (b.min(), b.max());
                        let found: Vec<_> = idx.items.iter().filter(|i| statics::overlaps(&i.aabb, &aabb) && overlap::touches(&lib, i, &aabb)).collect();
                        let hi = found.iter().any(|i| i.hi_res) || idx.in_tunnel(&aabb);
                        let srcs: Vec<Source<'_>> = found.iter().filter_map(|i| Some(Source { shape: i.shape(&meshes)?, transform: i.m, force_unwalkable: i.unwalkable })).collect();
                        let collect = t.elapsed().as_secs_f64() * 1e3;
                        let params = if hi { grid.p.params_hi } else { grid.p.params };
                        let got = nav.build_tile(&grid, &params, x, y, Some(&terrain.terrain(None)), &srcs, &[], Knobs::default()).ok();
                        out.push(([x, y], collect, t.elapsed().as_secs_f64() * 1e3 - collect, hi, got));
                    }
                    out
                })
            })
            .collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let wall = wall.elapsed().as_secs_f64();
    let bytes: usize = done.iter().filter_map(|d| d.4.as_ref()).map(Vec::len).sum();
    eprintln!("built {} of {} ({} empty) in {wall:.1} s wall on {threads} threads; tile data {} MB; rss {before} -> {} MB", done.len(), near.len(), done.iter().filter(|d| d.4.is_none()).count(), bytes >> 20, rss_mb());
    for (what, hi) in [("coarse", false), ("fine", true)] {
        let mut ms: Vec<f64> = done.iter().filter(|d| d.3 == hi).map(|d| d.2).collect();
        if ms.is_empty() {
            continue;
        }
        ms.sort_by(f64::total_cmp);
        let at = |q: f64| ms[((ms.len() - 1) as f64 * q) as usize];
        eprintln!("{what}: {} tiles, build ms mean {:.2} p50 {:.2} p99 {:.2} max {:.2}, sum {:.1} s", ms.len(), ms.iter().sum::<f64>() / ms.len() as f64, at(0.5), at(0.99), at(1.0), ms.iter().sum::<f64>() / 1e3);
    }
    eprintln!("collecting: sum {:.1} s; whole map ~{:.0} s wall", done.iter().map(|d| d.1).sum::<f64>() / 1e3, wall * step as f64);
    let mut nav = NavMesh::empty(&native, grid.p).unwrap();
    let mut worst = 0.0f64;
    let t = Instant::now();
    for d in &done {
        let one = Instant::now();
        if let Some(data) = &d.4 {
            assert!(nav.add_tile(d.0[0], d.0[1], data));
        }
        worst = worst.max(one.elapsed().as_secs_f64() * 1e3);
    }
    eprintln!("added in {:?}, worst {worst:.3} ms; rss {} MB", t.elapsed(), rss_mb());
}
