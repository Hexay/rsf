//! Map loading, height queries, checksum, spawn search and the World request.

use md5::{Digest, Md5};
use rsf_net::{Packet, Payload, WorldRequest};
use rsf_proto::generated::protobuf::{PathData, PrefabData, WorldMessageMessageType};

use super::harness::*;
use crate::testing::{synthetic_map, write_synthetic_map};
use crate::world::checksum::{Checksum, world_checksum};
use crate::world::map::{from_bytes, load, size_and_seed_from_name};
use crate::world::spawn::find_spawn_point;

fn temp_dir(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("rsf-server-{}-{name}", std::process::id()))
}

#[test]
fn seed_and_size_come_from_the_vanilla_file_name() {
    assert_eq!(
        size_and_seed_from_name("proceduralmap.1000.12345.289.map"),
        Some((1000, 12345))
    );
    assert_eq!(size_and_seed_from_name("custom.map"), None);
    let dir = temp_dir("names");
    let path = write_synthetic_map(&dir, 1000, 77).unwrap();
    let w = load(&path, None).unwrap();
    assert_eq!((w.size, w.seed), (1000, 77));
    assert!(
        load(&path, Some(78)).is_err(),
        "server.seed must agree with the file"
    );
    let wrong = dir.join("proceduralmap.2000.77.289.map");
    std::fs::copy(&path, &wrong).unwrap();
    assert!(
        load(&wrong, None).is_err(),
        "file name size must match the map"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn height_is_bilinear_over_the_terrain() {
    let w = from_bytes(&synthetic_map(1000, -20.0, 30.0), 1).unwrap();
    let h = |x| w.height.height(x, 0.0);
    // One short is 1000/32766 m.
    let tol = 0.05;
    assert!((h(-500.0) + 20.0).abs() < tol);
    assert!((h(500.0) - 30.0).abs() < tol);
    assert!((h(0.0) - 5.0).abs() < tol);
    assert!((h(250.0) - 17.5).abs() < tol);
    assert!((h(-9000.0) + 20.0).abs() < tol, "clamped outside the map");
}

#[test]
fn checksum_hashes_ids_and_the_top_three_float_bytes() {
    assert_eq!(world_checksum(&[]), "d41d8cd98f00b204e9800998ecf8427e");
    let mut c = Checksum::default();
    c.add_u32(0x0403_0201);
    c.add_f32(1.0, 3);
    c.add_f32(-0.0, 4);
    let bytes = [1u8, 2, 3, 4, 0x00, 0x80, 0x3f, 0, 0, 0, 0];
    let want: String = Md5::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(c.md5(), want);
}

#[test]
fn spawn_search_finds_dry_land() {
    let w = from_bytes(&synthetic_map(1000, -20.0, 30.0), 1).unwrap();
    // West of x = -80 the slope is under the sea.
    let p = find_spawn_point(&w.height, (-400.0, 0.0));
    assert!(p.x > -90.0 && p.y > 1.0, "{p:?}");
    assert!((p.y - w.height.height(p.x, p.z)).abs() < 1e-4);
}

#[test]
fn world_messages_batch_like_vanilla() {
    let mut w = from_bytes(&synthetic_map(1000, 0.0, 10.0), 1).unwrap();
    w.prefabs = vec![PrefabData::default(); 250];
    w.paths = vec![PathData::default(); 25];
    let m = crate::conn::world_transfer::world_messages(&w);
    let shape: Vec<_> = m
        .iter()
        .map(|m| (m.prefabs.len(), m.paths.len(), m.status))
        .collect();
    use WorldMessageMessageType as T;
    assert_eq!(
        shape,
        vec![
            (100, 0, T::Receive),
            (100, 0, T::Receive),
            (50, 10, T::Receive),
            (0, 10, T::Receive),
            (0, 5, T::Done)
        ]
    );
}

#[test]
fn world_request_streams_once_when_transfer_is_on() {
    let mut h = Harness::with(|c| c.level_transfer = true);
    h.connect(1);
    h.send(1, user_info(5).encode().unwrap());
    let out = h.send(1, WorldRequest(WorldRequest::REQUEST).encode().unwrap());
    let ps = packets(&out, 1);
    let [Packet::WorldData(d)] = ps.as_slice() else {
        panic!("{}", names(&ps).join(","));
    };
    assert_eq!((d.0.prefabs.len(), d.0.paths.len()), (2, 1));
    assert_eq!(d.0.status, WorldMessageMessageType::Done);
    let again = h.send(1, WorldRequest(WorldRequest::REQUEST).encode().unwrap());
    assert!(packets(&again, 1).is_empty());
}

/// The vanilla map in out/maps (gitignored; see docs/server/SERVER.md for how it got there).
#[test]
#[ignore = "needs out/maps/proceduralmap.1000.12345.289.map"]
fn vanilla_map_heights_match_its_prefabs() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../out/maps/proceduralmap.1000.12345.289.map"
    );
    let w = load(std::path::Path::new(path), None).unwrap();
    assert_eq!((w.size, w.seed, w.prefabs.len()), (1000, 12345, 796));
    // Decor sits on the terrain: the inferred TerrainMeta.Position.y = -500 puts it there.
    let mut d: Vec<f32> = w
        .prefabs
        .iter()
        .filter(|p| p.category.as_deref() == Some("Decor"))
        .map(|p| (p.position.y - w.height.height(p.position.x, p.position.z)).abs())
        .collect();
    d.sort_by(f32::total_cmp);
    let median = d[d.len() / 2];
    assert!(median < 1.0, "median |decor y - terrain| = {median}");
    println!("checksum {} median decor offset {median}", w.checksum);
}
