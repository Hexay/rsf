//! The train tracks worked out from a map file (`vehicle::engine::tracks_of_map`) against vanilla's dump of the same
//! map, by bits (`Debug` writes a float's shortest exact digits and the zero's sign). Tracks sharing a path have no order
//! in a dump, so each is found by its place and curve.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value;

use super::player_water::OUT;
use crate::math::unity::distance_v;
use crate::math::unity::transform::{local, world_position};
use crate::truth::StringPool;
use crate::truth::trains::{Spline, SplineData, TrainTracks};
use crate::vehicle::engine::track_join::{Joint, Track, link, split};
use crate::vehicle::engine::tracks_of_map;
use crate::world::layers::TerrainLayers;

fn truth() -> PathBuf {
    std::env::var_os("RSF_STAGED_TRUTH").map_or_else(|| Path::new(OUT).join("truth/26139947"), PathBuf::from)
}

fn key(s: &Spline, curves: &[SplineData]) -> String {
    format!("{} {} {:?} {:?}", s.path, s.data_index, s.chain, curves[s.data])
}

fn same_as_vanilla(map: &str, dump: &str) {
    let out = Path::new(OUT);
    let truth = truth();
    let info = crate::world::map::load(&out.join(map), None).unwrap();
    let bytes = std::fs::read(out.join(map)).unwrap();
    let layers = TerrainLayers::from_map(&rsf_map::parse(&bytes).unwrap()).unwrap();
    let pool = std::fs::read_to_string(truth.join("stringpool.json")).unwrap();
    let pool = StringPool::new(crate::truth::string_pool(&pool).unwrap());
    let started = std::time::Instant::now();
    let tracks_of_map::Joined { tracks: ours, curves, cars } = tracks_of_map::joined(&truth, &info, Some(&layers), &pool).unwrap();
    println!("{} worked out in {:?}: {} tracks", info.size, started.elapsed(), ours.len());

    let raw: Value = serde_json::from_str(&std::fs::read_to_string(out.join(dump)).unwrap()).unwrap();
    let vanilla = TrainTracks::from_json(&raw, |_| None);
    let keys: Vec<String> = ours.iter().map(|t| key(&t.spline, &curves)).collect();
    let their_keys: Vec<String> = vanilla.splines.iter().map(|s| key(s, &vanilla.datas)).collect();
    let by_key: HashMap<&str, usize> = keys.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
    assert_eq!(by_key.len(), keys.len(), "two tracks alike");
    let pose = |s: &Spline| format!("{} {} {:?}", s.path, s.data_index, s.chain);
    let strangers: Vec<&Spline> = vanilla.splines.iter().zip(&their_keys).filter(|(_, k)| !by_key.contains_key(k.as_str())).map(|(s, _)| s).collect();
    if let Some(s) = strangers.first() {
        let place = |s: &Spline| world_position(&s.chain);
        let near = ours.iter().min_by(|a, b| distance_v(place(&a.spline), place(s)).total_cmp(&distance_v(place(&b.spline), place(s)))).unwrap();
        panic!("{} tracks are not ours, the first:\n{}\nour nearest:\n{}", strangers.len(), pose(s), pose(&near.spline));
    }
    assert_eq!(ours.len(), vanilla.splines.len());
    for ((theirs, v), k) in vanilla.splines.iter().zip(raw["splines"].as_array().unwrap()).zip(&their_keys) {
        let t = &ours[by_key[k.as_str()]];
        let links = |k: &str| -> Vec<Joint> {
            let joint = |l: &Value| Joint {
                track: by_key[their_keys[l[0].as_u64().unwrap() as usize].as_str()],
                reverse: l[1] == 1,
                angle: f32::from_bits(u32::from_str_radix(l[2].as_str().unwrap(), 16).unwrap()),
            };
            v[k].as_array().unwrap().iter().map(joint).collect()
        };
        assert_eq!(format!("{:?} {:?}", t.next, t.prev), format!("{:?} {:?}", links("next"), links("prev")), "{}", theirs.path);
        let rest = |s: &Spline, hierarchy: i64| format!("{:?} {:?} {} {} {} {} {hierarchy}", s.rotation, s.local_scale, s.straightest_next, s.straightest_prev, s.is_station, s.above_ground_spawn);
        assert_eq!(rest(&t.spline, t.hierarchy.into()), rest(theirs, v["hierarchy"].as_i64().unwrap()), "{}", theirs.path);
    }
    let offsets = |c: &Value| format!("{} {} {}", c["prefab"], c["frontBogieLocalOffset"], c["rearBogieLocalOffset"]);
    let cars: Vec<String> = cars.iter().map(offsets).collect();
    for c in raw["cars"].as_array().unwrap() {
        assert!(cars.contains(&offsets(c)), "{c}");
    }
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn the_small_maps_tracks_are_vanillas() {
    same_as_vanilla("m2-26139947/proceduralmap.1000.12345.289.map", "truth/26139947/trains.1000.12345.json");
}

#[test]
#[ignore = "needs out/m2-26139947-2000 and out/truth/26139947"]
fn the_big_maps_tracks_are_vanillas() {
    same_as_vanilla("m2-26139947-2000/proceduralmap.2000.2026.289.map", "truth/26139947/trains.2000.2026.json");
}

#[test]
#[ignore = "needs out/truth-stage/exact-more-43 and out/truth/26139947"]
fn the_largest_maps_tracks_and_rails_are_vanillas() {
    same_as_vanilla("truth-stage/exact-more-43/v43-dump/proceduralmap.4250.7.289.map", "truth-stage/exact-more-43/v43-dump-loaded/trains.4250.7.json");
}

fn track(data_index: i32, hierarchy: i32, points: &[Vec3], along: Vec3) -> Track {
    let chain = vec![local(Vec3::ZERO, Quat::IDENTITY)];
    let spline = Spline { path: String::new(), data: 0, data_index, chain, rotation: Quat::IDENTITY, local_scale: Vec3::ONE, next: vec![], prev: vec![], straightest_next: 0, straightest_prev: 0, is_station: false, above_ground_spawn: false };
    Track { spline, hierarchy, siding: None, lut_interval: 0.25, points: points.to_vec(), tangents: vec![along; points.len()], next: vec![], prev: vec![] }
}

#[test]
fn a_siding_cuts_the_rail_it_leaves() {
    let z = |z: f32| v3(0.0, 0.0, z);
    let rail = track(-1, 0, &[z(0.0), z(10.0), z(20.0), z(30.0), z(40.0)], z(1.0));
    let siding = track(-1, 2, &[z(20.0), v3(1.0, 0.0, 30.0)], z(1.0));
    let mut tracks = vec![rail, siding];
    split(&mut tracks);
    let lengths: Vec<usize> = tracks.iter().map(|t| t.points.len()).collect();
    assert_eq!(lengths, [3, 2, 3]);
    link(&mut tracks);
    let next: Vec<(usize, bool)> = tracks[0].next.iter().map(|j| (j.track, j.reverse)).collect();
    assert_eq!(next, [(2, false), (1, false)]);
    assert_eq!(tracks[0].spline.straightest_next, 0);
    assert_eq!((tracks[1].prev[0].track, tracks[2].prev[0].track), (0, 0));
}
