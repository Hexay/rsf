//! The cargo ship's data worked out from a map file (`events::cargo::of_map`) against vanilla's dump of the same map,
//! by bits (`Debug` writes a float's shortest exact digits and the zero's sign).

use std::path::{Path, PathBuf};

use rsf_physics::{Vec3, v3};

use super::player_water::OUT;
use crate::events::cargo::data::CargoData;
use crate::events::cargo::{of_map, patrol};
use crate::truth::StringPool;

const COLLIDERS: &str = "physics/26139947/colliders5.bin";

fn truth() -> PathBuf {
    std::env::var_os("RSF_STAGED_TRUTH").map_or_else(|| Path::new(OUT).join("truth/26139947"), PathBuf::from)
}

fn first_difference<T: std::fmt::Debug>(name: &str, ours: &[T], vanilla: &[T]) -> Option<String> {
    let text = |l: &[T]| l.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>();
    let (a, b) = (text(ours), text(vanilla));
    let i = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i))?;
    Some(format!("{name}: {} for {}; [{i}] {:?} for {:?}", a.len(), b.len(), a.get(i), b.get(i)))
}

fn same_as_vanilla(map: &str, dump: &str) {
    let out = Path::new(OUT);
    let parsed = crate::physics::parse_map(&out.join(map)).unwrap();
    let physics = crate::physics::load(&parsed, Some(&out.join(COLLIDERS))).unwrap();
    let info = crate::world::map::load(&out.join(map), None).unwrap();
    let truth = truth();
    let pool = std::fs::read_to_string(truth.join("stringpool.json")).unwrap();
    let pool = StringPool::new(crate::truth::string_pool(&pool).unwrap());
    let vanilla = CargoData::load(&out.join(dump)).unwrap();
    let started = std::time::Instant::now();
    let ours = of_map::build(&truth, &info, &physics, &pool).unwrap();
    println!("{} worked out in {:?}: {} points, {} harbors", info.size, started.elapsed(), ours.patrol.len(), ours.harbors.len());
    let off: Vec<String> = [
        first_difference("patrol", &ours.patrol, &vanilla.patrol),
        first_difference("harbors", &ours.harbors, &vanilla.harbors),
        first_difference("avoid", &ours.avoid, &vanilla.avoid),
        first_difference("crate spawns", &ours.crate_spawns, &vanilla.crate_spawns),
        first_difference("spawn groups", &ours.spawn_groups, &vanilla.spawn_groups),
    ]
    .into_iter()
    .flatten()
    .collect();
    assert!(off.is_empty(), "{}", off.join("\n"));
}

#[test]
#[ignore = "needs out/m2-26139947, out/physics/26139947 and out/truth/26139947"]
fn the_small_maps_cargo_is_vanillas() {
    same_as_vanilla("m2-26139947/proceduralmap.1000.12345.289.map", "truth/26139947/cargo.1000.12345.json");
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/physics/26139947 and out/truth/26139947"]
fn the_big_maps_cargo_is_vanillas() {
    same_as_vanilla("m2-26139947-2000/proceduralmap.2000.2026.289.map", "truth/26139947/cargo.2000.2026.json");
}

#[test]
#[ignore = "needs out/truth-stage/exact-more-43 and out/physics/26139947"]
fn the_largest_maps_cargo_is_vanillas() {
    same_as_vanilla("truth-stage/exact-more-43/v43-dump/proceduralmap.4250.7.289.map", "truth-stage/exact-more-43/v43-dump-loaded/cargo.4250.7.json");
}

#[test]
fn a_patrol_path_stops_where_the_sweeps_are_blocked() {
    let island = |at: Vec3, _: Vec3| at.x * at.x + at.z * at.z < 500.0 * 500.0;
    let path = patrol::generate_ocean_patrol_path(1000.0, island).unwrap();
    assert!(path.len() > 8);
    for p in path {
        let r = (p.x * p.x + p.z * p.z).sqrt();
        assert!((495.9..500.0).contains(&r), "{r}");
    }
    assert!(patrol::generate_ocean_patrol_path(1000.0, |_, _| false).is_none(), "no land: the points never stop");
}

#[test]
fn a_line_is_simplified_to_its_corners() {
    let line = [0.0, 10.0, 20.0, 30.0, 40.0].map(|x| v3(x, 0.0, if x == 20.0 { 6.0 } else { 0.0 }));
    assert_eq!(patrol::simplify(&line, 5.0), [0, 2, 4]);
    assert_eq!(patrol::simplify(&line, 6.0), [0, 4]);
}
