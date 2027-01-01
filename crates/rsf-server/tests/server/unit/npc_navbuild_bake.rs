//! A map nobody baked (`navbuild::bake`): its navmesh is built by the workers while the world ticks, the
//! tiles land row by row, and a tile asked for again lands once, last.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_nav::build::params::Grid;
use rsf_nav::build::tile::Knobs;
use rsf_physics::library::ColliderLibrary;
use rsf_server::npc::navbuild::bake::{Bake, Parts, default_payload};
use rsf_server::npc::navbuild::cells::Cells;
use rsf_server::npc::navbuild::statics::{Aabb, Index, overlaps};
use rsf_server::npc::navbuild::{MapInputs, TerrainLayers, collect, worker};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const SIZE: u32 = 1000;
const RES: usize = 513;

struct Bench {
    native: PathBuf,
    grid: Grid,
    inputs: Arc<MapInputs>,
    lib: Arc<ColliderLibrary>,
    deep: Arc<Vec<i16>>,
}

/// `None` without the install.
fn bench() -> Option<Bench> {
    let native = PathBuf::from(format!("{ROOT}/../rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so"));
    if !native.is_file() {
        return None;
    }
    let lib = Arc::new(ColliderLibrary::load(Path::new(&format!("{ROOT}/{}", crate::config::DEFAULT_COLLIDERS))).unwrap());
    // hills of 0 to 20 m (16383 is the sea level of a 1000 m high terrain)
    let hill = |i: usize| 16_711 + (((i % RES) as f32 * 0.1).sin() * ((i / RES) as f32 * 0.1).cos() * 300.0) as i16;
    let terrain = TerrainLayers { size: SIZE as f32, height: (0..RES * RES).map(hill).collect(), height_res: RES, alpha: vec![255; RES * RES], alpha_res: RES };
    let statics = Index { items: vec![], tunnels: vec![], vols: Default::default() };
    let inputs = Arc::new(MapInputs::new(terrain, statics, Default::default()));
    let deep = Arc::new(vec![0; inputs.terrain.height_res * inputs.terrain.height_res]);
    Some(Bench { native, grid: Grid::new(default_payload(SIZE as f32)), inputs, lib, deep })
}

impl Bench {
    fn start(&self, w: &mut World, nav: &NavMesh, tiles: Vec<[i32; 2]>) -> Bake {
        let ctx = worker::Ctx { nav: nav.share(), grid: Grid::new(self.grid.p), inputs: self.inputs.clone(), lib: self.lib.clone(), deep: self.deep.clone() };
        Bake::start(w, ctx, tiles)
    }

    /// Ticks until the bake is done: what landed, in order.
    fn finish(&self, w: &mut World, nav: &mut NavMesh, bake: &mut Bake) -> Vec<[i32; 2]> {
        let parts = Parts { grid: &self.grid, inputs: &self.inputs, lib: &self.lib };
        let (began, mut landed) = (Instant::now(), Vec::new());
        while !bake.is_built() {
            assert!(began.elapsed() < Duration::from_secs(60), "stuck after {} tiles", landed.len());
            landed.extend(bake.tick(w, nav, &parts));
            std::thread::sleep(Duration::from_millis(1));
        }
        landed
    }

    /// Tile `t` built on its own, as the queue on a baked map builds it.
    fn alone(&self, w: &mut World, nav: &NavMesh, t: [i32; 2]) -> bool {
        let b = self.grid.expand(self.grid.tile_bounds(t[0], t[1]));
        let aabb = (b.min(), b.max());
        let got = collect::collect(w, std::iter::empty(), &self.inputs, &self.lib, &aabb, false).over(self.inputs.statics_touching(&self.lib, &aabb), &self.inputs, &aabb);
        worker::build(nav, &self.grid, &self.inputs, &self.lib, &self.deep, Knobs::default(), t, &got).is_ok()
    }
}

fn rows(n: [i32; 2]) -> Vec<[i32; 2]> {
    (0..n[1]).flat_map(|y| (0..n[0]).map(move |x| [x, y])).collect()
}

#[test]
fn every_tile_lands_row_by_row() {
    let Some(b) = bench() else { return };
    let mut w = World::new();
    let mut nav = NavMesh::empty(&b.native, b.grid.p).unwrap();
    let tiles = rows(b.grid.p.tile_num);
    let want: Vec<[i32; 2]> = tiles.iter().copied().filter(|&t| b.alone(&mut w, &nav, t)).collect();
    assert!(want.len() > 1000, "{}", want.len());
    let mut bake = b.start(&mut w, &nav, tiles);
    assert_eq!(nav.change_version(), 0, "nothing is built at the start");
    let landed = b.finish(&mut w, &mut nav, &mut bake);
    assert!(landed == want, "{} landed, {} expected, first apart {:?}", landed.len(), want.len(), landed.iter().zip(&want).find(|(a, b)| a != b));
    let missing = want.iter().filter(|t| {
        let c = b.grid.tile_bounds(t[0], t[1]);
        nav.sample_position(c.center, [3.0, 500.0, 3.0], false, false).is_none()
    });
    assert!(missing.count() * 20 < want.len());
}

#[test]
fn a_tile_asked_for_again_lands_once_and_last() {
    let Some(b) = bench() else { return };
    let mut w = World::new();
    let mut nav = NavMesh::empty(&b.native, b.grid.p).unwrap();
    let all = rows(b.grid.p.tile_num);
    let tiles: Vec<[i32; 2]> = all.into_iter().filter(|&t| b.alone(&mut w, &nav, t)).take(300).collect();
    let mut bake = b.start(&mut w, &nav, tiles.clone());
    let parts = Parts { grid: &b.grid, inputs: &b.inputs, lib: &b.lib };
    // some are with the workers now: their results no longer count
    let mut landed = bake.tick(&mut w, &mut nav, &parts);
    assert!(landed.is_empty());
    bake.request(tiles[0]);
    bake.request(tiles[200]);
    bake.request(tiles[0]);
    bake.drop_tile(tiles[1]);
    landed.extend(b.finish(&mut w, &mut nav, &mut bake));
    let mut want: Vec<[i32; 2]> = tiles.iter().enumerate().filter(|(i, _)| ![0, 1, 200].contains(i)).map(|(_, t)| *t).collect();
    want.extend([tiles[200], tiles[0]]);
    assert!(landed == want, "{} landed, {} expected: {:?}", landed.len(), want.len(), landed.iter().rev().take(3).collect::<Vec<_>>());
}

#[test]
fn cells_miss_no_box_and_keep_the_order() {
    let mut x = 12345u32;
    let mut r = |span: f32| {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (x >> 8) as f32 / 16_777_216.0 * span
    };
    let mut boxed = |side: f32| -> Aabb {
        let lo = [r(1000.0) - 500.0, r(100.0), r(1000.0) - 500.0];
        (lo, [lo[0] + r(side), lo[1] + r(side), lo[2] + r(side)])
    };
    let mut boxes: Vec<Aabb> = (0..3000).map(|i| boxed(if i % 50 == 0 { 400.0 } else { 20.0 })).collect();
    boxes.push(([-4000.0; 3], [4000.0; 3]));
    let cells = Cells::new(boxes.iter().map(|b| Some(*b)));
    for _ in 0..500 {
        let q = boxed(15.0);
        let all: Vec<u32> = (0u32..).zip(&boxes).filter(|(_, b)| overlaps(b, &q)).map(|(i, _)| i).collect();
        let near: Vec<u32> = cells.near(&q).into_iter().filter(|i| overlaps(&boxes[*i as usize], &q)).collect();
        assert_eq!(near, all);
    }
}
