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
use rsf_server::npc::navbuild::indnav::{IndNav, IndNavs};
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
    fn start(&self, nav: &NavMesh, tiles: Vec<[i32; 2]>) -> Bake {
        let ctx = worker::Ctx { nav: nav.share(), inputs: self.inputs.clone(), lib: self.lib.clone() };
        Bake::start(ctx, tiles.into_iter().map(|t| (None, t)).collect())
    }

    /// A tick's landed tiles of the map's navmesh.
    fn tick(&self, w: &mut World, nav: &mut NavMesh, bake: &mut Bake) -> Vec<[i32; 2]> {
        let parts = Parts { grid: &self.grid, ind: &IndNavs::default(), inputs: &self.inputs, lib: &self.lib };
        bake.tick(w, nav, &mut [], &parts).into_iter().map(|t| t.1).collect()
    }

    /// Ticks until the bake is done: what landed, in order.
    fn finish(&self, w: &mut World, nav: &mut NavMesh, bake: &mut Bake) -> Vec<[i32; 2]> {
        let (began, mut landed) = (Instant::now(), Vec::new());
        while !bake.is_built() {
            assert!(began.elapsed() < Duration::from_secs(60), "stuck after {} tiles", landed.len());
            landed.extend(self.tick(w, nav, bake));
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
    let mut bake = b.start(&nav,tiles);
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
    let mut bake = b.start(&nav,tiles.clone());
    // some are with the workers now: their results no longer count
    let mut landed = b.tick(&mut w, &mut nav, &mut bake);
    assert!(landed.is_empty());
    bake.request((None, tiles[0]));
    bake.request((None, tiles[200]));
    bake.request((None, tiles[0]));
    bake.drop_tile(&nav, (None, tiles[1]));
    landed.extend(b.finish(&mut w, &mut nav, &mut bake));
    let mut want: Vec<[i32; 2]> = tiles.iter().enumerate().filter(|(i, _)| ![0, 1, 200].contains(i)).map(|(_, t)| *t).collect();
    want.extend([tiles[200], tiles[0]]);
    assert!(landed == want, "{} landed, {} expected: {:?}", landed.len(), want.len(), landed.iter().rev().take(3).collect::<Vec<_>>());
}

/// `IsBuilt`: every tile built or failed once; until then nothing is found on those that are there.
#[test]
fn an_unfinished_navmesh_is_not_used() {
    let Some(b) = bench() else { return };
    let mut w = World::new();
    let mut nav = NavMesh::empty(&b.native, b.grid.p).unwrap();
    let mut tiles: Vec<[i32; 2]> = rows(b.grid.p.tile_num).into_iter().filter(|&t| b.alone(&mut w, &nav, t)).take(301).collect();
    let last = tiles.pop().unwrap();
    let mut bake = b.start(&nav, tiles.iter().copied().chain([last]).collect());
    b.tick(&mut w, &mut nav, &mut bake);
    // the last one is asked for again each time before it can land
    let (began, mut landed) = (Instant::now(), 0);
    while landed < tiles.len() {
        assert!(began.elapsed() < Duration::from_secs(60), "stuck after {landed} tiles");
        bake.request((None, last));
        landed += b.tick(&mut w, &mut nav, &mut bake).iter().filter(|&&t| t != last).count();
        std::thread::sleep(Duration::from_millis(1));
    }
    let c = b.grid.tile_bounds(tiles[150][0], tiles[150][1]).center;
    let found = |nav: &NavMesh| nav.sample_position(c, [3.0, 500.0, 3.0], false, false).is_some();
    assert!(!nav.is_built() && !found(&nav), "one tile is missing");
    bake.drop_tile(&nav, (None, last));
    assert!(nav.is_built() && found(&nav), "the last one failed: it is built");
    bake.request((None, tiles[150]));
    assert!(nav.is_built(), "built once is built");
}

/// An oil rig's or an island's tiles go through the same workers, onto its own navmesh and in its own grid.
#[test]
fn a_separate_navmesh_is_built_beside_a_loaded_one() {
    let Some(b) = bench() else { return };
    let mut w = World::new();
    let mut nav = NavMesh::empty(&b.native, b.grid.p).unwrap();
    let turned = [0.0, 0.0, 0.0, 1.0];
    let at = |x: f32| IndNav::new("rig".into(), rsf_physics::v3(x, 10.0, 50.0), turned, [60.0, 80.0, 40.0], false, x > 0.0, &b.grid.p);
    let mut ind = IndNavs(vec![at(-100.0), at(100.0), at(300.0)], Default::default());
    let mut meshes = ind.meshes(Some(&b.native));
    let mut bake = b.start(&nav, vec![]);
    assert!(nav.is_built(), "a loaded navmesh stays in use");
    ind.rebuild_all().into_iter().for_each(|t| bake.request(t));
    ind.0[2].removed = true;
    let parts = Parts { grid: &b.grid, ind: &ind, inputs: &b.inputs, lib: &b.lib };
    let (began, mut landed) = (Instant::now(), Vec::new());
    while !bake.is_built() {
        assert!(began.elapsed() < Duration::from_secs(60), "stuck after {} tiles", landed.len());
        landed.extend(bake.tick(&mut w, &mut nav, &mut meshes, &parts));
        std::thread::sleep(Duration::from_millis(1));
    }
    let want: Vec<_> = ind.rebuild_all().into_iter().filter(|t| t.0 != Some(2)).collect();
    assert!(landed == want, "{landed:?}, expected {want:?}");
    assert_eq!(nav.change_version(), 0, "the map's navmesh got a tile");
    assert_eq!(meshes.iter().map(|m| m.is_built()).collect::<Vec<_>>(), [true, true, false]);
    for (i, x) in [(0, -100.0), (1, 100.0)] {
        let m = meshes[i].nav.as_mut().unwrap().get_mut();
        assert!(m.sample_position([x, 10.0, 50.0], [3.0, 50.0, 3.0], false, false).is_some(), "nothing to stand on at {x}");
    }
}

/// box.wooden.large.
const CRATE: u32 = 2_206_646_561;

#[test]
fn a_listed_entity_is_built_round_as_on_a_baked_map() {
    use rsf_server::entity::colliders::EntityColliders;
    use rsf_server::entity::{NetId, Networkable, Transform};
    use rsf_server::math::Vec3;
    let Some(b) = bench() else { return };
    assert!(b.lib.prefab(CRATE).is_some_and(|p| !p.is_empty()));
    let mut w = World::new();
    let empty = NavMesh::empty(&b.native, b.grid.p).unwrap();
    let mut alone = NavMesh::empty(&b.native, b.grid.p).unwrap();
    let mut baked = NavMesh::empty(&b.native, b.grid.p).unwrap();
    let n = b.grid.p.tile_num[0] / 2;
    let tiles: Vec<[i32; 2]> = (n - 3..n + 3).flat_map(|y| (n - 3..n + 3).map(move |x| [x, y])).collect();
    let without = NavMesh::empty(&b.native, b.grid.p).unwrap();
    let mut bare = b.start(&without, tiles.clone());
    b.finish(&mut w, &mut without.share(), &mut bare);
    let ground = |x: f32, z: f32| without.sample_position([x, 10.0, z], [0.5, 500.0, 0.5], false, false);
    for (i, [x, z]) in [[2.0, 3.0], [-9.5, 4.0], [12.0, -11.0]].into_iter().enumerate() {
        let y = ground(x, z).unwrap().0[1];
        let net = Networkable { id: NetId(i as u64 + 1), prefab_id: CRATE, group: None, creation_frame: 0 };
        w.spawn((net, EntityColliders::default(), Transform { position: Vec3 { x, y, z }, rotation: Vec3 { x: 0.0, y: 30.0 * i as f32, z: 0.0 } }));
    }
    let live = collect::live(&mut w, &b.inputs, &b.lib);
    assert_eq!(live.len(), 3);
    for &t in &tiles {
        let c = b.grid.expand(b.grid.tile_bounds(t[0], t[1]));
        let aabb = (c.min(), c.max());
        let got = collect::collect(&mut w, live.iter(), &b.inputs, &b.lib, &aabb, false).over(vec![], &b.inputs, &aabb);
        let data = worker::build(&empty, &b.grid, &b.inputs, &b.lib, &b.deep, Knobs::default(), t, &got).unwrap();
        alone.add_tile(t[0], t[1], &data);
    }
    let mut bake = b.start(&baked, tiles.clone());
    b.finish(&mut w, &mut baked, &mut bake);
    let at = |nav: &NavMesh, i: i32| nav.sample_position([(i % 120) as f32 * 0.25 - 15.0, 10.0, (i / 120) as f32 * 0.25 - 15.0], [0.1, 500.0, 0.1], false, false).map(|s| s.0);
    let differ = |a: &NavMesh, b: &NavMesh| (0..120 * 120).filter(|&i| at(a, i) != at(b, i)).count();
    assert_eq!(differ(&baked, &alone), 0);
    let moved = differ(&baked, &without);
    assert!(moved > 50, "{moved}");

    // one goes: its tiles, asked for again, are built from a list of their own
    let gone = w.query::<(Entity, &Networkable)>().iter(&w).find(|(_, n)| n.id.0 == 1).unwrap().0;
    w.despawn(gone);
    tiles.iter().for_each(|&t| bake.request((None, t)));
    b.finish(&mut w, &mut baked, &mut bake);
    let left = differ(&baked, &without);
    assert!(left > 0 && left < moved, "{left} of {moved}");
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
