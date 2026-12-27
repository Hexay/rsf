//! The on-disk tile cache (`build::cache`). Its own binary: `enable` is process-wide.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use rsf_nav::NavMesh;
use rsf_nav::build::cache;
use rsf_nav::build::native::Job;
use rsf_nav::build::params::{Bounds, BuildParams, BuildVolume, Grid, Payload};
use rsf_nav::build::tile::{Knobs, Shape, Source, translate};
use rsf_nav::ffi::V3;

const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so");

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("rsf-navtiles-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
    fn files(&self) -> Vec<PathBuf> {
        std::fs::read_dir(&self.0).unwrap().map(|d| d.unwrap().path()).collect()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

fn params() -> BuildParams {
    BuildParams {
        cell_size: 0.25,
        cell_height: 0.1,
        agent_height: 1.8,
        agent_radius: 0.25,
        agent_max_climb: 0.5,
        agent_max_slope: 50.0,
        tile_size: 64.0,
        partition_type: 0,
        max_nodes: 2048,
        min_region_size_meters: 1.0,
        filter_low_hanging_obstacles: 1,
        filter_ledge_spans: 1,
        filter_walkable_low_height_spans: 1,
        build_detail_mesh: 1,
    }
}

/// Tile `k`: a floor with a step on it, turned unwalkable for odd `k`, a door volume for every third.
fn build(nav: &NavMesh, grid: &Grid, k: i32) -> Vec<u8> {
    let x = k as f32 * 0.3;
    let sources = [
        Source { shape: Shape::Box { size: [40.0, 0.2, 40.0] }, transform: translate([8.0, 0.0, 8.0]), force_unwalkable: false },
        Source { shape: Shape::Box { size: [3.0, 1.5, 4.0] }, transform: translate([5.0 + x, 0.75, 8.0]), force_unwalkable: k % 2 == 1 },
    ];
    let mut v = BuildVolume { nverts: 4, hmin: -1.0, hmax: 3.0, area: 5, ..Default::default() };
    for (c, [vx, vz]) in v.verts.chunks_mut(3).zip([[10.0, 10.0], [12.0, 10.0], [12.0, 11.0], [10.0, 11.0]]) {
        c.copy_from_slice(&[vx, 0.0, vz]);
    }
    let volumes: &[BuildVolume] = if k % 3 == 0 { &[v] } else { &[] };
    nav.build_tile(grid, &params(), 0, 0, None, &sources, volumes, Knobs::default()).unwrap()
}

/// Fresh builds (cache off, two orders), then the same tiles stored, read back, and rebuilt over spoiled files.
#[test]
fn a_hit_is_the_fresh_build_and_a_spoiled_file_is_built_again() {
    if !Path::new(LIB).exists() {
        return;
    }
    let bounds = Bounds::new([8.0, 0.0, 8.0], [16.0, 20.0, 16.0]);
    let payload = Payload { version: 6, params: params(), params_hi: params(), bounds, tile_num: [1, 1] };
    let grid = Grid::new(payload);
    let plain = NavMesh::empty(Path::new(LIB), payload).unwrap();
    let fresh: Vec<Vec<u8>> = (0..12).map(|k| build(&plain, &grid, k)).collect();
    let mut back: Vec<Vec<u8>> = (0..12).rev().map(|k| build(&plain, &grid, k)).collect();
    back.reverse();
    assert_eq!(fresh, back, "a build depends on the ones before it");
    assert_eq!(cache::counts(), [0, 0, 0], "off until enabled");

    let dir = Dir::new("build");
    cache::enable(&dir.0).unwrap();
    let nav = NavMesh::empty(Path::new(LIB), payload).unwrap();
    let all = || (0..12).map(|k| build(&nav, &grid, k)).collect::<Vec<_>>();
    assert_eq!(all(), fresh);
    assert_eq!(cache::counts(), [0, 12, 0]);
    assert_eq!(all(), fresh);
    assert_eq!(cache::counts(), [12, 12, 0]);

    for (i, f) in dir.files().iter().enumerate() {
        let mut b = std::fs::read(f).unwrap();
        match i % 4 {
            0 => b[40] ^= 1,
            1 => b.truncate(b.len() - 1),
            2 => b.truncate(20),
            _ => b[3] ^= 1,
        }
        std::fs::write(f, b).unwrap();
    }
    assert_eq!(all(), fresh);
    assert_eq!(cache::counts(), [12, 24, 0], "every spoiled file misses");
    assert_eq!(all(), fresh);
    assert_eq!(cache::counts(), [24, 24, 0], "and is stored again");
}

#[test]
fn every_input_moves_the_key() {
    let (p, verts, tris, areas) = (params(), [V3 { x: 1.0, y: 2.0, z: 3.0 }; 3], [0, 1, 2], [62u8]);
    let vol = [BuildVolume::default()];
    let job = || Job { params: &p, tile: [1, 2], min: V3::default(), max: verts[0], verts: &verts, tris: &tris, areas: Some(&areas), volumes: &vol, knobs: Knobs::default() };
    let host = [7u8; 32];
    let base = cache::key(&host, &job());
    assert_eq!(base, cache::key(&host, &job()));

    let mut other = host;
    other[31] ^= 1;
    let mut keys = vec![base, cache::key(&other, &job())];
    let mut with = |f: &dyn Fn(&mut Job<'_>)| {
        let mut j = job();
        f(&mut j);
        keys.push(cache::key(&host, &j));
    };
    with(&|j| j.tile[0] = 3);
    with(&|j| j.tile[1] = 3);
    with(&|j| j.min.y = -0.0);
    with(&|j| j.max.z = 3.000_000_2);
    with(&|j| j.areas = None);
    with(&|j| j.areas = Some(&[]));
    with(&|j| j.areas = Some(&[61]));
    with(&|j| j.volumes = &[]);
    with(&|j| j.knobs.legacy = true);
    with(&|j| j.knobs.detail_dist = 6.0);
    with(&|j| j.knobs.detail_error = 2.0);
    with(&|j| j.verts = &[V3 { x: 1.0, y: 2.0, z: 3.0 }; 2]);
    with(&|j| j.tris = &[0, 2, 1]);
    let moved_vert = [verts[0], verts[1], V3 { x: 1.000_000_1, ..verts[2] }];
    let hi = BuildParams { build_detail_mesh: 0, ..p };
    let door = [BuildVolume { area: 5, ..vol[0] }];
    keys.push(cache::key(&host, &Job { verts: &moved_vert, ..job() }));
    keys.push(cache::key(&host, &Job { params: &hi, ..job() }));
    keys.push(cache::key(&host, &Job { volumes: &door, ..job() }));
    let n = keys.len();
    keys.sort_by_key(|k| *k.as_bytes());
    keys.dedup();
    assert_eq!(keys.len(), n);
}

#[test]
fn prune_keeps_the_newest_tiles_and_drops_dead_temp_files() {
    let dir = Dir::new("prune");
    let old = |s: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(s);
    for (name, age) in [("a", 400), ("b", 300), ("c", 200), ("d", 100), ("1-0.tmp", 7200), ("2-0.tmp", 1)] {
        let f = std::fs::File::create(dir.0.join(name)).unwrap();
        f.set_len(100).unwrap();
        f.set_modified(old(age)).unwrap();
    }
    let left = || {
        let mut n: Vec<String> = dir.files().iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        n.sort();
        n
    };
    cache::prune(&dir.0, 500);
    assert_eq!(left(), ["2-0.tmp", "a", "b", "c", "d"]);
    cache::prune(&dir.0, 400);
    assert_eq!(left(), ["2-0.tmp", "c", "d"]);
}
