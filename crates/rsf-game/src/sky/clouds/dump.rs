//! `RSF_CLOUDS_DUMP=<dir>`: reads the cloud targets back every `DUMP_EVERY` frames (the last
//! one before exit is the shot's) as EXR, rows top-first like `shader-oracle reference`'s
//! VolumeCloudsDrawPass export, plus `ambient.txt`: the per-kernel comparison against vanilla's
//! kernels.

use super::images::CloudImageSet;
use bevy::prelude::*;
use bevy::render::gpu_readback::{ReadbackComplete, ReadbackOnce};
use std::path::PathBuf;

const DUMP_EVERY: u32 = 30;

fn half(b: [u8; 2]) -> f32 {
    let h = u16::from_le_bytes(b);
    let (s, e, m) = ((h >> 15) as u32, ((h >> 10) & 31) as u32, (h & 1023) as u32);
    let mag = match e {
        0 => m as f32 * 2f32.powi(-24),
        31 => f32::INFINITY,
        _ => f32::from_bits(((e + 112) << 23) | (m << 13)),
    };
    if s == 1 { -mag } else { mag }
}

/// Rgba16Float rows (padded to wgpu's 256-byte copy alignment) as top-first RGBA f32.
fn decode(data: &[u8], w: u32, h: u32) -> Vec<[f32; 4]> {
    let row = w as usize * 8;
    let pitch = if data.len() >= row.next_multiple_of(256) * h as usize { row.next_multiple_of(256) } else { row };
    (0..h as usize)
        .rev()
        .flat_map(|y| {
            let r = &data[y * pitch..y * pitch + row];
            r.as_chunks::<8>().0.iter().map(|t| std::array::from_fn(|i| half([t[2 * i], t[2 * i + 1]]))).collect::<Vec<_>>()
        })
        .collect()
}

pub fn dump(mut commands: Commands, set: Option<Res<CloudImageSet>>, images: Res<Assets<Image>>, mut frame: Local<u32>) {
    let Ok(dir) = std::env::var("RSF_CLOUDS_DUMP") else { return };
    let Some(set) = set else { return };
    *frame += 1;
    if !frame.is_multiple_of(DUMP_EVERY) {
        return;
    }
    let dir = PathBuf::from(dir);
    let _ = std::fs::create_dir_all(&dir);
    let h = &set.handles;
    let targets = [
        ("cloud", &h.upscaled),
        ("cloud_low", &h.cloud),
        ("far_field", &h.far_field),
        ("weather", &h.weather),
        ("shadow", &h.shadow),
    ];
    for (name, handle) in targets {
        let Some(img) = images.get(handle) else { continue };
        let (w, ht) = (img.width(), img.height());
        let path = dir.join(format!("{name}.exr"));
        commands.spawn(ReadbackOnce::texture(handle.clone())).observe(move |ev: On<ReadbackComplete>| {
            let px = decode(&ev.data, w, ht);
            if let Err(e) = fidelity::exr::write_rgba(&path, w, ht, &px) {
                warn!("clouds: {}: {e}", path.display());
            }
        });
    }
    let path = dir.join("ambient.txt");
    commands.spawn(ReadbackOnce::buffer(set.ambient.clone())).observe(move |ev: On<ReadbackComplete>| {
        let v: Vec<f32> = ev.data.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let _ = std::fs::write(&path, format!("{v:?}\n"));
    });
}
