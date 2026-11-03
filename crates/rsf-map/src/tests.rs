#![allow(clippy::unwrap_used)]

use crate::{Error, Vec3, biome_planes, parse, square_res};

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn bytes_field(out: &mut Vec<u8>, n: u32, b: &[u8]) {
    varint(out, u64::from(n) << 3 | 2);
    varint(out, b.len() as u64);
    out.extend_from_slice(b);
}

fn varint_field(out: &mut Vec<u8>, n: u32, v: u64) {
    varint(out, u64::from(n) << 3);
    varint(out, v);
}

fn f32_field(out: &mut Vec<u8>, n: u32, v: f32) {
    varint(out, u64::from(n) << 3 | 5);
    out.extend_from_slice(&v.to_le_bytes());
}

fn vector(v: Vec3) -> Vec<u8> {
    let mut out = Vec::new();
    f32_field(&mut out, 1, v.x);
    f32_field(&mut out, 2, v.y);
    f32_field(&mut out, 3, v.z);
    out
}

fn world_payload() -> Vec<u8> {
    let mut w = Vec::new();
    varint_field(&mut w, 1, 1000);

    let mut layer = Vec::new();
    bytes_field(&mut layer, 1, b"height");
    bytes_field(&mut layer, 2, &[1, 0, 2, 0, 3, 0, 4, 0]);
    bytes_field(&mut w, 2, &layer);

    let mut alpha = Vec::new();
    bytes_field(&mut alpha, 1, b"alpha");
    bytes_field(&mut alpha, 2, &[255; 1024]);
    bytes_field(&mut w, 2, &alpha);

    let mut prefab = Vec::new();
    bytes_field(&mut prefab, 1, b"Monument");
    varint_field(&mut prefab, 2, 0xdead_beef);
    bytes_field(&mut prefab, 3, &vector(Vec3 { x: 1.0, y: 2.0, z: 3.0 }));
    bytes_field(&mut prefab, 5, &vector(Vec3 { x: 1.0, y: 1.0, z: 1.0 }));
    varint_field(&mut prefab, 99, 7);
    bytes_field(&mut w, 3, &prefab);

    let mut path = Vec::new();
    bytes_field(&mut path, 1, b"Road 0");
    varint_field(&mut path, 2, 1);
    f32_field(&mut path, 5, 8.5);
    varint_field(&mut path, 13, 128);
    bytes_field(&mut path, 15, &vector(Vec3 { x: 0.0, y: 0.0, z: 0.0 }));
    bytes_field(&mut path, 15, &vector(Vec3 { x: 5.0, y: 0.0, z: 5.0 }));
    bytes_field(&mut w, 4, &path);
    w
}

fn map_file(payload: &[u8], compressed: bool) -> Vec<u8> {
    let mut out = 10u32.to_le_bytes().to_vec();
    out.extend_from_slice(&1234i64.to_le_bytes());
    for chunk in payload.chunks(256) {
        let block = lz4_flex::block::compress(chunk);
        // lz4net stores a chunk verbatim when compressing doesn't shrink it.
        if compressed && block.len() < chunk.len() {
            varint(&mut out, 1);
            varint(&mut out, chunk.len() as u64);
            varint(&mut out, block.len() as u64);
            out.extend_from_slice(&block);
        } else {
            varint(&mut out, 0);
            varint(&mut out, chunk.len() as u64);
            out.extend_from_slice(chunk);
        }
    }
    out
}

#[test]
fn round_trips_world() {
    let payload = world_payload();
    for compressed in [false, true] {
        let map = parse(&map_file(&payload, compressed)).unwrap();
        assert_eq!((map.version, map.timestamp_ms, map.world.size), (10, 1234, 1000));
        assert_eq!(map.layer("height"), Some(&[1, 0, 2, 0, 3, 0, 4, 0][..]));
        assert_eq!(map.layer("alpha"), Some(&[255; 1024][..]));
        assert_eq!(map.layer("splat"), None);

        let [p] = &map.world.prefabs[..] else { panic!("one prefab") };
        assert_eq!((p.category.as_str(), p.id), ("Monument", 0xdead_beef));
        assert_eq!(p.position, Vec3 { x: 1.0, y: 2.0, z: 3.0 });
        assert_eq!(p.rotation, Vec3::default());

        let [r] = &map.world.paths[..] else { panic!("one path") };
        assert_eq!((r.name.as_str(), r.spline, r.width, r.splat), ("Road 0", true, 8.5, 128));
        assert_eq!(r.nodes.len(), 2);
    }
}

#[test]
fn from_layers_slices_each_layer() {
    let map = crate::Map::from_layers(500, [("height", vec![1, 2, 3, 4]), ("alpha", vec![9])]);
    assert_eq!(map.world.size, 500);
    assert_eq!(map.layer("height"), Some(&[1, 2, 3, 4][..]));
    assert_eq!(map.layer("alpha"), Some(&[9][..]));
    assert!(map.world.prefabs.is_empty());
}

#[test]
fn v9_has_no_timestamp() {
    let mut file = 9u32.to_le_bytes().to_vec();
    file.extend_from_slice(&map_file(&world_payload(), true)[12..]);
    let map = parse(&file).unwrap();
    assert_eq!((map.timestamp_ms, map.world.size), (0, 1000));
}

#[test]
fn rejects_bad_input() {
    assert!(matches!(parse(&11u32.to_le_bytes()), Err(Error::UnsupportedVersion(11))));
    assert!(matches!(parse(&[10, 0]), Err(Error::Truncated { .. })));
    let mut file = map_file(&world_payload(), false);
    file.truncate(file.len() - 1);
    assert!(matches!(parse(&file), Err(Error::Truncated { .. })));
}

#[test]
fn square_resolution() {
    assert_eq!(square_res(2 * 4097 * 4097, 2), Some(4097));
    assert_eq!(square_res(8 * 1024 * 1024, 8), Some(1024));
    assert_eq!(square_res(10, 4), None);
    assert_eq!(square_res(12, 4), None);
    assert_eq!(square_res(0, 2), None);
}

#[test]
fn biome_plane_count() {
    assert_eq!(biome_planes(4 * 2048 * 2048), Some((4, 2048)));
    assert_eq!(biome_planes(5 * 1024 * 1024), Some((5, 1024)));
    assert_eq!(biome_planes(1234), None);
}
