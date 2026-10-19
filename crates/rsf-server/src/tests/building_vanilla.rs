//! The corpus session's DoPlace messages (out/corpus/2026-10-19-vanilla-gather-realclient) on
//! the real map, save, colliders and placement data, against vanilla's responses: the foundation
//! at 182.826 s and the hemp seeds at 87.343 s / 126.353 s. Paths: `RSF_TRUTH`, `RSF_MAP`,
//! `RSF_SAVE`, `RSF_COLLIDERS`, `RSF_BUILDING` (defaults under the repo's out/).

use std::path::PathBuf;
use std::time::Duration;

use super::building_harness::*;
use super::harness::Harness;
use crate::config::ServerConfig;
use crate::conn::auth::DevAuth;
use crate::sim::{Content, Sim};

const FOUNDATION: u32 = 72_949_757;
const HEMP: u32 = 3_587_624_038;
const WOOD: i32 = -151_838_493;

fn path(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(
        || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(default),
        PathBuf::from,
    )
}

/// The real world with every spawn at `spawn` (the player's eyes 1.5 m above).
fn site(spawn: [f32; 3]) -> Builder {
    let truth_dir = path("RSF_TRUTH", "out/truth/25675327");
    let map_path = path("RSF_MAP", "out/m2/proceduralmap.1000.12345.289.map");
    let truth = crate::truth::load(&truth_dir).unwrap();
    let parsed = crate::physics::parse_map(&map_path).unwrap();
    let colliders = path("RSF_COLLIDERS", "out/physics/25675327/colliders.bin");
    let building = crate::building::load::load(
        &truth_dir,
        &path("RSF_BUILDING", "out/building/25675327/placement.json"),
        &truth.items,
        &truth.prefabs,
    )
    .unwrap();
    let spawns = std::fs::read_to_string(truth_dir.join("spawns.json")).unwrap();
    let content = Content {
        blocks: crate::stability::BlockDefs::load(&truth_dir).unwrap(),
        building,
        physics: Some(crate::physics::load(&parsed, Some(&colliders)).unwrap()),
        layers: crate::world::layers::TerrainLayers::from_map(&parsed).ok(),
        spawns: Some(crate::truth::spawns::SpawnPopulations::from_json(&spawns).unwrap()),
        save: Some(
            crate::world::sav::load(&path("RSF_SAVE", "out/m2/proceduralmap.1000.12345.289.sav"))
                .unwrap(),
        ),
        truth,
        ..Default::default()
    };
    let mut cfg = ServerConfig::new(map_path.clone());
    cfg.spawn_point = Some((spawn, Some(0.0)));
    let map = crate::world::map::load(&map_path, None).unwrap();
    let mut sim = Sim::new(cfg, map, Box::new(DevAuth::default()), content);
    sim.step(Duration::ZERO, Vec::new());
    Builder::new(Harness {
        sim,
        now: Duration::from_millis(1),
    })
}

fn close(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

#[test]
#[ignore = "needs out/ (truth, m2 map + save, colliders, placement.json)"]
fn foundation_doplace_matches_vanilla() {
    let mut b = site([-181.24382, 26.286013 - 1.5, 29.524511]);
    let held = b.hold("building.planner");
    b.give_main("wood", 480);
    let msg = on_terrain(
        FOUNDATION,
        v3(-184.62048, 25.73119, 31.595823),
        v3(0.0, 1.0, 0.0),
        v3(-181.24382, 26.286013, 29.524511),
        v3(-0.8441651, -0.13870597, 0.5178281),
    );
    let ps = b.place(held, &msg);
    let snap =
        snapshot(&ps, FOUNDATION).unwrap_or_else(|| panic!("no foundation: {:?}", commands(&ps)));
    let be = snap.base_entity.as_deref().unwrap();
    assert!(
        close(be.pos.x, -184.62048, 1e-4)
            && close(be.pos.y, 25.73119, 1e-4)
            && close(be.pos.z, 31.595823, 1e-4),
        "{:?}",
        be.pos
    );
    assert!(
        close(be.rot.x, 0.0, 1e-3) && close(be.rot.y, 301.5258, 1e-3) && close(be.rot.z, 0.0, 1e-3),
        "{:?}",
        be.rot
    );
    assert_eq!(be.flags, 256);
    assert_eq!(snap.base_combat.as_deref().unwrap().health, 10.0);
    assert_eq!(snap.building_block.as_deref().unwrap().grade, 0);
    assert_eq!(snap.decay_entity.as_deref().unwrap().building_id, 1);
    assert!(
        commands(&ps).contains(&"note.inv \"-151838493\" \"-50\"".to_owned()),
        "{:?}",
        commands(&ps)
    );
    assert_eq!(b.amount(WOOD), 430);
}

/// A seed's Socket_Free pose: the terrain normal, rolled by the aim (`blendAimAngle`).
fn seed(
    spawn: [f32; 3],
    pos: [f32; 3],
    normal: [f32; 3],
    origin: [f32; 3],
    dir: [f32; 3],
    rot: [f32; 3],
) {
    let mut b = site(spawn);
    let held = b.hold("seed.hemp");
    let a = |v: [f32; 3]| v3(v[0], v[1], v[2]);
    let ps = b.place(
        held,
        &on_terrain(HEMP, a(pos), a(normal), a(origin), a(dir)),
    );
    let snap = snapshot(&ps, HEMP).unwrap_or_else(|| panic!("no hemp: {:?}", commands(&ps)));
    let be = snap.base_entity.as_deref().unwrap();
    assert!(
        close(be.pos.x, pos[0], 1e-4)
            && close(be.pos.y, pos[1], 1e-4)
            && close(be.pos.z, pos[2], 1e-4),
        "{:?}",
        be.pos
    );
    let wrap = |d: f32| (d - 360.0 * (d / 360.0).round()).abs();
    assert!(
        wrap(be.rot.x - rot[0]) < 1e-2
            && wrap(be.rot.y - rot[1]) < 1e-2
            && wrap(be.rot.z - rot[2]) < 1e-2,
        "{:?} vs {rot:?}",
        be.rot
    );
    assert_eq!(snap.base_combat.as_deref().unwrap().health, 10.0);
    assert!(snap.growable_entity.is_some());
    assert!(b.spawned(HEMP).len() == 1);
}

#[test]
#[ignore = "needs out/ (truth, m2 map + save, colliders, placement.json)"]
fn seed_doplaces_match_vanilla() {
    seed(
        [-107.18091, 7.3587546 - 1.5, 127.56708],
        [-105.56815, 5.7611494, 125.78967],
        [0.23980974, 0.9591803, 0.1498811],
        [-107.18091, 7.3587546, 127.56708],
        [0.5593757, -0.55412036, -0.6164816],
        [359.43185, 326.20508, 343.58115],
    );
    seed(
        [-164.98651, 27.187098 - 1.5, 73.10457],
        [-167.13402, 25.945057, 73.97596],
        [0.18216352, 0.9714794, 0.15180294],
        [-164.98651, 27.187098, 73.10457],
        [-0.81672734, -0.47236544, 0.33140224],
        [8.203313, 103.78741, 11.001945],
    );
}
