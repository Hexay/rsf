//! Test support shared by unit and integration tests: a synthetic `.map`, written in vanilla's
//! container layout (WorldSerialization.Save) with one uncompressed LZ4Stream chunk.

use std::path::{Path, PathBuf};

use rsf_proto::Message;
use rsf_proto::generated::protobuf::{MapData, PathData, PrefabData, VectorData, WorldData};

/// Heightmap resolution of the synthetic map (vanilla is `2^n + 1`).
pub const SYNTHETIC_RES: usize = 65;

/// A `size` m map whose terrain rises linearly west → east from `low` to `high` metres, with two
/// prefabs and one path. Heights encode as vanilla's shorts around `TerrainMeta.Position.y`.
pub fn synthetic_map(size: u32, low: f32, high: f32) -> Vec<u8> {
    let short = |y: f32| (((y + 500.0) / 1000.0) * 32766.0).round() as i16;
    let mut height = Vec::with_capacity(SYNTHETIC_RES * SYNTHETIC_RES * 2);
    for _z in 0..SYNTHETIC_RES {
        for x in 0..SYNTHETIC_RES {
            let t = x as f32 / (SYNTHETIC_RES - 1) as f32;
            height.extend_from_slice(&short(low + (high - low) * t).to_le_bytes());
        }
    }
    let v = |x, y, z| VectorData { x, y, z };
    let prefab = |id, x| PrefabData {
        category: Some("Decor".into()),
        id,
        position: v(x, 1.0, 2.0),
        rotation: v(0.0, 90.0, 0.0),
        scale: v(1.0, 1.0, 1.0),
    };
    let world = WorldData {
        size,
        maps: vec![MapData {
            name: Some("height".into()),
            data: Some(height),
        }],
        prefabs: vec![prefab(111, 10.0), prefab(222, -10.0)],
        paths: vec![PathData {
            name: Some("Road 0".into()),
            width: 10.0,
            nodes: vec![v(0.0, 0.0, 0.0), v(50.0, 0.0, 0.0)],
            ..Default::default()
        }],
    };
    let payload = world.to_bytes().unwrap_or_default();
    let mut out = Vec::new();
    out.extend_from_slice(&10u32.to_le_bytes());
    out.extend_from_slice(&0i64.to_le_bytes());
    out.push(0); // chunk flags: stored, not compressed
    varint(&mut out, payload.len() as u64);
    out.extend_from_slice(&payload);
    out
}

/// Writes [`synthetic_map`] as `proceduralmap.<size>.<seed>.289.map` under `dir`.
pub fn write_synthetic_map(dir: &Path, size: u32, seed: u32) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("proceduralmap.{size}.{seed}.289.map"));
    std::fs::write(&path, synthetic_map(size, -20.0, 30.0))?;
    Ok(path)
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}
