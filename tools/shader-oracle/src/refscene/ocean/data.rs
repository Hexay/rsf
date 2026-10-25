//! The dumped ocean as vanilla's inputs: rsf-game's wave arrays (`OCEAN_WAVES`) as the
//! displacement / slope / foam texture arrays, its shore map (`OCEAN_SHORE`) as
//! `Terrain_ShoreVector` (distance in texels, w = 1: ocean everywhere) and `Terrain_HeightSlope`
//! (x = terrain height), the frame behind the water as `_WaterPreFogBackgroundTexture`, and the
//! camera-centred grid as 4-point quad patches.

use crate::assets::Res;
use crate::scene::{Image, ImageKind, Target, Vertex};
use fidelity::drawlist::{OCEAN_SHORE, OCEAN_WAVES, Ocean};
use rsf_assets::typed::TextureSettings;
use rsf_assets::upload::GpuFormat;
use std::path::Path;

/// The pre-fog background's RGBM range: the forward PS decodes `rgb * a * 97`.
const BACKGROUND_RANGE: f32 = 97.0;

fn settings(filter: i32, wrap: i32) -> Option<TextureSettings> {
    Some(TextureSettings {
        filter_mode: filter,
        aniso: 1,
        mip_bias: 0.0,
        wrap_u: wrap,
        wrap_v: wrap,
        wrap_w: wrap,
    })
}

/// Bilinear, repeating (the wave arrays tile).
pub fn linear_wrap() -> Option<TextureSettings> {
    settings(1, 0)
}

/// Bilinear, clamped.
pub fn linear_clamp() -> Option<TextureSettings> {
    settings(1, 1)
}

fn float_image(name: &str, kind: ImageKind, size: (u32, u32), layers: u32, px: &[[f32; 4]]) -> Image {
    Image {
        name: name.into(),
        kind,
        width: size.0,
        height: size.1,
        layers,
        mips: 1,
        format: GpuFormat::Rgba32f,
        srgb: false,
        data: px.iter().flatten().flat_map(|v| v.to_le_bytes()).collect(),
        settings: linear_clamp(),
    }
}

/// A 1x1 float texture.
pub fn solid(name: &str, v: [f32; 4]) -> Image {
    float_image(name, ImageKind::D2, (1, 1), 1, &[v])
}

fn half(bits: [u8; 2]) -> f32 {
    crate::d3d::readback::half(u16::from_le_bytes(bits))
}

pub struct WaveArrays {
    /// rgb displacement, a Jacobian.
    pub displacement: Image,
    /// dDy/dx, dDy/dz, dDx/dx, dDz/dz.
    pub slopes: Image,
    /// The Jacobian in every channel (the forward PS reads foam folds from `.x`).
    pub folds: Image,
}

pub fn waves(dir: &Path, o: &Ocean) -> Res<WaveArrays> {
    let bytes = std::fs::read(dir.join(OCEAN_WAVES))?;
    let n = o.wave_size as usize;
    let texels = n * n * 2;
    if bytes.len() != texels * 8 * 2 {
        return Err(format!("{OCEAN_WAVES}: {} bytes, want {}", bytes.len(), texels * 16).into());
    }
    let decode = |b: &[u8]| -> Vec<[f32; 4]> {
        b.as_chunks::<8>()
            .0
            .iter()
            .map(|t| std::array::from_fn(|c| half([t[2 * c], t[2 * c + 1]])))
            .collect()
    };
    let (d, s) = bytes.split_at(texels * 8);
    let (disp, slopes) = (decode(d), decode(s));
    let folds: Vec<[f32; 4]> = disp.iter().map(|p| [p[3]; 4]).collect();
    let size = (o.wave_size, o.wave_size);
    let array = |name: &str, px: &[[f32; 4]]| {
        let mut img = float_image(name, ImageKind::Array, size, 2, px);
        img.settings = linear_wrap();
        img
    };
    Ok(WaveArrays {
        displacement: array("ocean displacement", &disp),
        slopes: array("ocean slopes", &slopes),
        folds: array("ocean folds", &folds),
    })
}

pub struct ShoreImages {
    pub shore_vector: Image,
    pub height_slope: Image,
}

pub fn shore(dir: &Path, o: &Ocean) -> Res<ShoreImages> {
    let bytes = std::fs::read(dir.join(OCEAN_SHORE))?;
    let n = o.shore_size as usize;
    if bytes.len() != n * n * 16 {
        return Err(format!("{OCEAN_SHORE}: {} bytes for {n}²", bytes.len()).into());
    }
    let texels: Vec<[f32; 4]> = bytes
        .as_chunks::<16>()
        .0
        .iter()
        .map(|t| std::array::from_fn(|c| f32::from_le_bytes([t[4 * c], t[4 * c + 1], t[4 * c + 2], t[4 * c + 3]])))
        .collect();
    let per_texel = n as f32 / o.terrain_size;
    let vectors: Vec<[f32; 4]> = texels.iter().map(|t| [t[0], t[1], t[2] * per_texel, 1.0]).collect();
    let heights: Vec<[f32; 4]> = texels.iter().map(|t| [t[3], 0.0, 0.0, 0.0]).collect();
    let size = (o.shore_size, o.shore_size);
    Ok(ShoreImages {
        shore_vector: float_image("Terrain_ShoreVector", ImageKind::D2, size, 1, &vectors),
        height_slope: float_image("Terrain_HeightSlope", ImageKind::D2, size, 1, &heights),
    })
}

/// The frame behind the water, RGBM-encoded for the forward PS without quantisation (float
/// texels, a = 1 / range).
pub fn background(frame: &Target) -> Image {
    let px: Vec<[f32; 4]> = frame.pixels.iter().map(|p| [p[0], p[1], p[2], 1.0 / BACKGROUND_RANGE]).collect();
    float_image("_WaterPreFogBackgroundTexture", ImageKind::D2, (frame.width, frame.height), 1, &px)
}

/// The grid as quad patches in world space. Corner order (x0, z0), (x0, z1), (x1, z1), (x1, z0):
/// with the tessellator's clockwise output this makes the top side front-facing under the
/// render-texture flip (the other order sends every pixel down the underwater branch).
pub fn patches(o: &Ocean) -> (Vec<Vertex>, Vec<u32>) {
    let n = o.grid_axis.len();
    let [ox, oz] = o.grid_origin;
    let vertices = o
        .grid_axis
        .iter()
        .flat_map(|&z| {
            o.grid_axis.iter().map(move |&x| Vertex {
                pos: [ox + x, o.level, oz + z],
                normal: [0.0, 1.0, 0.0],
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv: [[0.0; 4]; 4],
                color: [1.0; 4],
            })
        })
        .collect();
    let mut idx = Vec::with_capacity((n - 1) * (n - 1) * 4);
    for z in 0..n as u32 - 1 {
        for x in 0..n as u32 - 1 {
            let at = |dx: u32, dz: u32| (z + dz) * n as u32 + x + dx;
            idx.extend([at(0, 0), at(0, 1), at(1, 1), at(1, 0)]);
        }
    }
    (vertices, idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_cover_the_grid_around_its_origin() {
        let o = Ocean {
            material: fidelity::drawlist::AssetKey {
                cab: "x".into(),
                path_id: 1,
            },
            level: 0.5,
            time: 0.0,
            globals: Default::default(),
            grid_axis: vec![-1.0, 0.0, 2.0],
            grid_origin: [10.0, -4.0],
            wave_size: 2,
            shore_size: 2,
            terrain_size: 100.0,
        };
        let (v, i) = patches(&o);
        assert_eq!((v.len(), i.len()), (9, 16));
        let corner = |k: usize| v[i[k] as usize].pos;
        // First patch: (x0, z0), (x0, z1), (x1, z1), (x1, z0).
        assert_eq!(corner(0), [9.0, 0.5, -5.0]);
        assert_eq!(corner(1), [9.0, 0.5, -4.0]);
        assert_eq!(corner(2), [10.0, 0.5, -4.0]);
        assert_eq!(corner(3), [10.0, 0.5, -5.0]);
    }
}
