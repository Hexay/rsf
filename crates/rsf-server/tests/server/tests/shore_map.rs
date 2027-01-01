//! The shore map worked out from a map file (`world::shore_map`) against vanilla's dump of the same map, by bits.

use std::path::Path;

use rsf_vehicle::shore::{Shore, ShoreData};

use super::player_water::OUT;
use crate::world::layers::TerrainLayers;
use crate::world::{map, shore_map};

/// The dumps' machine: a Ryzen 7 5800X (`cpu family` 25), 16 threads.
const DUMP_CPU: [&str; 2] = ["AuthenticAMD", "25"];
const DUMP_WORKERS: usize = 15;

/// Directions come out of `rcpps`, whose bits are the CPU's own (docs/server/VEHICLES-FAMILIES.md § Shore drift).
fn on_the_dumps_cpu() -> bool {
    let info = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let field = |name: &str| info.lines().find(|l| l.starts_with(name)).and_then(|l| l.split(':').nth(1)).map_or("", str::trim);
    [field("vendor_id"), field("cpu family")] == DUMP_CPU
}

fn differing(name: &str, ours: &[f32], vanilla: &[f32]) -> Option<String> {
    assert_eq!(ours.len(), vanilla.len(), "{name}");
    let off: Vec<usize> = (0..ours.len()).filter(|&i| ours[i].to_bits() != vanilla[i].to_bits()).collect();
    let &first = off.first()?;
    let worst = off.iter().map(|&i| (ours[i] - vanilla[i]).abs()).fold(0.0, f32::max);
    Some(format!("{name}: {} of {} differ, by up to {worst:e}; first [{first}] {:e} for {:e}", off.len(), ours.len(), ours[first], vanilla[first]))
}

fn compare(name: &str, ours: &ShoreData, vanilla: &ShoreData) -> Vec<String> {
    let frame = |m: &ShoreData| (m.size, m.distance_scale.to_bits(), m.position.map(f32::to_bits), m.one_over_size.map(f32::to_bits));
    assert_eq!(frame(ours), frame(vanilla), "{name}");
    let channel = |m: &ShoreData, k: usize| m.vectors.iter().map(|v| v[k]).collect::<Vec<_>>();
    let first = if on_the_dumps_cpu() {
        0
    } else {
        println!("skipped: {name} directions (not an AMD family 25 CPU, the one the dump was made on)");
        2
    };
    let vectors = (first..4).filter_map(|k| differing(&format!("{name} vector {k}"), &channel(ours, k), &channel(vanilla, k)));
    differing(&format!("{name} distance"), &ours.distances, &vanilla.distances).into_iter().chain(vectors).collect()
}

fn same_as_vanilla(map: &str, dump: &str) {
    let out = Path::new(OUT);
    let path = out.join(map);
    let (info, bytes) = (map::load(&path, None).unwrap(), std::fs::read(&path).unwrap());
    let layers = TerrainLayers::from_map(&rsf_map::parse(&bytes).unwrap()).unwrap();
    let started = std::time::Instant::now();
    let ours = shore_map::of_world(info.seed, &info.height, &layers, DUMP_WORKERS);
    println!("{} worked out in {:?}", info.size, started.elapsed());
    let vanilla = Shore::load(&out.join(dump)).unwrap();
    assert_eq!((ours.world_size, ours.seed), (vanilla.world_size, vanilla.seed));
    assert_eq!((ours.deep_center, ours.deep_extents), (vanilla.deep_center, vanilla.deep_extents));
    let off = [compare("mainland", &ours.mainland, &vanilla.mainland), compare("deep sea", &ours.deep, &vanilla.deep)].concat();
    assert!(off.is_empty(), "{}", off.join("\n"));
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn the_small_maps_shore_is_vanillas() {
    same_as_vanilla("m2-26139947/proceduralmap.1000.12345.289.map", "truth/26139947/shore.1000.12345.bin");
}

#[test]
#[ignore = "needs out/m2-26139947-2000 and out/truth/26139947"]
fn the_big_maps_shore_is_vanillas() {
    same_as_vanilla("m2-26139947-2000/proceduralmap.2000.2026.289.map", "truth/26139947/shore.2000.2026.bin");
}

#[test]
#[ignore = "needs out/truth-stage/exact-more-43/v43-dump and v43-dump-loaded"]
fn a_map_with_rails_has_vanillas_shore() {
    let dir = "truth-stage/exact-more-43/v43-dump";
    same_as_vanilla(&format!("{dir}/proceduralmap.4250.7.289.map"), &format!("{dir}-loaded/shore.4250.7.bin"));
}

#[test]
#[ignore = "needs out/truth-stage/exact-more-37/m4000c"]
fn the_largest_maps_shore_is_vanillas() {
    let dir = "truth-stage/exact-more-37/m4000c";
    same_as_vanilla(&format!("{dir}/proceduralmap.4000.7.289.map"), &format!("{dir}/shore.4000.7.bin"));
}
