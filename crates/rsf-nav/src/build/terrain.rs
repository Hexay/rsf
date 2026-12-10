//! `BackgroundTileBuilder.ExtractTerrainGeometry` over `TerrainHeightMap.HeightSampler` and
//! `TerrainAlphaMap.AlphaSampler`. Mono evaluates each statement in double and narrows at the store.

use crate::ffi::V3;
use rsf_unity::cast::MonoClamp;

/// `BitUtility.Short2Float`.
const SHORT: f32 = 3.051944e-5;
/// `BitUtility.Byte2Float`.
const BYTE: f32 = 0.003921569;

/// A square map layer as `TerrainMeta` holds it: row-major `z * res + x`.
pub struct Layer<'a, T> {
    pub data: &'a [T],
    pub res: usize,
}

/// `TerrainMeta.Position`/`Size` of a `size` map (origin at the centre, y from −500 over 1000 m).
#[derive(Debug, Clone, Copy)]
pub struct TerrainMeta {
    pub position: [f32; 3],
    pub size: [f32; 3],
}

impl TerrainMeta {
    pub fn of_world(size: f32) -> Self {
        Self { position: [-0.5 * size, -500.0, -0.5 * size], size: [size, 1000.0, size] }
    }
}

use rsf_unity::mathf::{clamp01, lerp_exact as lerp};

struct Axis {
    scale: f32,
    base: f32,
}

impl Axis {
    fn new(num: f32, origin: f32, size: f32) -> Self {
        Self { scale: (f64::from(num) / f64::from(size)) as f32, base: (-f64::from(origin) * (f64::from(num) / f64::from(size))) as f32 }
    }

    fn at(&self, w: f32) -> f32 {
        (f64::from(w) * f64::from(self.scale) + f64::from(self.base)) as f32
    }
}

/// port: TerrainHeightMap.HeightSampler.SampleRow
/// Gotcha: Mono keeps the local `num` in double here (unlike `BeginRow`'s); `navbuild_terrain`
/// rules out every other narrowing combination.
fn height_row(h: &Layer<'_, i16>, m: &TerrainMeta, ax: &Axis, row: (usize, usize, f32), x: f32) -> f32 {
    let len = h.res - 1;
    let num = f64::from(x) * f64::from(ax.scale) + f64::from(ax.base);
    let i = rsf_unity::cast::f64_i32(num);
    let t = clamp01((num - f64::from(i)) as f32);
    let i = (i.max(0) as usize).min(len);
    let d = usize::from(num < len as f64);
    let s = |k: usize| f32::from(h.data[k]) * SHORT;
    let (top, bot, wz) = row;
    let a = lerp(s(top + i), s(top + i + d), t);
    let b = lerp(s(bot + i), s(bot + i + d), t);
    (f64::from(m.position[1]) + ((f64::from(b) - f64::from(a)) * f64::from(wz) + f64::from(a)) * f64::from(m.size[1])) as f32
}

/// port: TerrainAlphaMap.AlphaSampler.SampleRow
fn alpha_row(al: &Layer<'_, u8>, ax: &Axis, row: (usize, usize, f32), x: f32) -> f32 {
    let len = al.res - 1;
    let num = ax.at(x);
    let i = rsf_unity::cast::f32_i32(num).mono_clamp(0, len as i32) as usize;
    let j = (i + 1).min(len);
    let t = clamp01(num - i as f32);
    let s = |k: usize| f32::from(al.data[k]) * BYTE;
    let (top, bot, wz) = row;
    let a = f64::from(lerp(s(top + i), s(top + j), t));
    let (b0, b1) = (f64::from(s(bot + i)), f64::from(s(bot + j)));
    (((b1 - b0) * f64::from(t) + b0 - a) * f64::from(wz) + a) as f32
}

/// `DeepSeaManager.DeepSeaBounds` (centre (−5900, 0, 0), size 4000).
pub const DEEP_SEA_MIN: [f32; 2] = [-7900.0, -2000.0];
pub const DEEP_SEA_SIZE: f32 = 4000.0;

/// port: DeepSeaManager.IsInsideDeepSea(Vector3) at y 0 (`Bounds.Contains`).
pub fn inside_deep_sea(x: f32, z: f32) -> bool {
    (x + 5900.0).abs() <= 2000.0 && z.abs() <= 2000.0
}

/// `TerrainHeightMap.CreateSampler(deepSea)`'s frame: `DeepSeaBounds` in xz, the map's y.
pub fn deep_sea_meta(m: &TerrainMeta) -> TerrainMeta {
    TerrainMeta { position: [DEEP_SEA_MIN[0], m.position[1], DEEP_SEA_MIN[1]], size: [DEEP_SEA_SIZE, m.size[1], DEEP_SEA_SIZE] }
}

/// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.ExtractTerrainGeometry
/// Heightmap vertices of the `tile`-metre square at `corner` (y ignored), skipping holes (height
/// < −1) and alpha-cut texels (< 0.1). `h` is sampled over `m` (the map, or the deep sea's own
/// heightmap over `deep_sea_meta`), the alpha map always over `am`, the map's.
#[allow(clippy::too_many_arguments)]
pub fn extract(h: &Layer<'_, i16>, m: &TerrainMeta, al: &Layer<'_, u8>, am: &TerrainMeta, corner: [f32; 3], tile: i32, verts: &mut Vec<V3>, tris: &mut Vec<i32>) {
    let n = (tile + 1) as usize;
    let mut idx = vec![-1i32; n * n];
    let (hl, al_len) = ((h.res - 1) as f32, (al.res - 1) as f32);
    let (hx, hz) = (Axis::new(hl, m.position[0], m.size[0]), Axis::new(hl, m.position[2], m.size[2]));
    let one_over = [1.0 / am.size[0], 1.0 / am.size[2]];
    let alpha_axis = |o: f32, k: f32| {
        let scale = (f64::from(k) * f64::from(al_len)) as f32;
        Axis { scale, base: (-f64::from(o) * f64::from(scale)) as f32 }
    };
    let (ax, az) = (alpha_axis(am.position[0], one_over[0]), alpha_axis(am.position[2], one_over[1]));
    let mut k = 0;
    for i in 0..n {
        let z = (f64::from(corner[2]) + i as f64) as f32;
        let hrow = {
            let num = hz.at(z);
            let r = rsf_unity::cast::f32_i32(num);
            let wz = clamp01(num - r as f32);
            let r = (r.max(0) as usize).min(h.res - 1);
            let top = r * h.res;
            (top, top + if num < hl { h.res } else { 0 }, wz)
        };
        let arow = {
            let num = az.at(z);
            let r = rsf_unity::cast::f32_i32(num).mono_clamp(0, al.res as i32 - 1) as usize;
            let r2 = (r + 1).min(al.res - 1);
            (r * al.res, r2 * al.res, clamp01(num - r as f32))
        };
        for j in 0..n {
            let x = (f64::from(corner[0]) + j as f64) as f32;
            let y = height_row(h, m, &hx, hrow, x);
            if y >= -1.0 && alpha_row(al, &ax, arow, x) >= 0.1 {
                idx[k] = verts.len() as i32;
                verts.push(V3 { x, y, z });
            }
            k += 1;
        }
    }
    let t = tile as usize;
    let mut k = 0;
    for _ in 0..t {
        for _ in 0..t {
            let (a, b, c, d) = (idx[k], idx[k + t + 1], idx[k + 1], idx[k + t + 2]);
            if a != -1 && b != -1 && c != -1 {
                tris.extend([a, b, c]);
            }
            if c != -1 && b != -1 && d != -1 {
                tris.extend([c, b, d]);
            }
            k += 1;
        }
        k += 1;
    }
}
