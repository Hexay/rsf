//! The `.map`'s terrain as the client builds it: the textures TerrainMeta binds
//! (`TerrainSplatMap`/`TerrainBiomeMap`/`TerrainAlphaMap`/`TerrainHeightMap` GenerateTextures:
//! RGBA8 linear, clamped, bilinear; the biome map with box mips) and the terrain mesh from the
//! "terrain" layer at full resolution, triangles split along (x, z)-(x+1, z+1) as rsf-game's.
//! The client BC3-compresses the biome and normal textures; these are uncompressed.

use crate::assets::Res;
use crate::scene::{Image, ImageKind, Vertex};
use rsf_assets::typed::TextureSettings;
use rsf_assets::upload::GpuFormat;
use rsf_physics::terrain::normal_texture::normal_texture;
use rsf_physics::terrain::{POSITION_Y, SHORT_2_FLOAT, SIZE_Y};
use rustmap_format::Map;

const CLAMPED_BILINEAR: TextureSettings = TextureSettings {
    filter_mode: 1,
    aniso: 1,
    mip_bias: 0.0,
    wrap_u: 1,
    wrap_v: 1,
    wrap_w: 1,
};

pub struct MapTextures {
    pub control0: Image,
    pub control1: Image,
    pub biome: Image,
    pub alpha: Image,
    pub normal: Image,
}

fn rgba(name: &str, side: usize, texels: Vec<[u8; 4]>) -> Image {
    Image {
        name: name.into(),
        kind: ImageKind::D2,
        width: side as u32,
        height: side as u32,
        layers: 1,
        mips: 1,
        format: GpuFormat::Rgba8,
        srgb: false,
        data: texels.into_flattened(),
        settings: Some(CLAMPED_BILINEAR),
    }
}

/// `img` with a full box-filtered mip chain (`Texture2D.Apply(updateMipmaps)`).
fn with_mips(mut img: Image) -> Image {
    let (mut w, mut h) = (img.width as usize, img.height as usize);
    let mut level = img.data.clone();
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |xx: usize, yy: usize| level[(yy.min(h - 1) * w + xx.min(w - 1)) * 4 + c] as u32;
                    let s = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
                    next[(y * nw + x) * 4 + c] = ((s + 2) / 4) as u8;
                }
            }
        }
        img.data.extend_from_slice(&next);
        img.mips += 1;
        (w, h, level) = (nw, nh, next);
    }
    img.settings = Some(TextureSettings {
        filter_mode: 2,
        ..CLAMPED_BILINEAR
    });
    img
}

/// Square side of a plane-major layer of `planes` bytes per texel.
fn side(len: usize, planes: usize) -> Option<usize> {
    let res = ((len / planes.max(1)) as f64).sqrt().round() as usize;
    (res > 0 && res * res * planes == len).then_some(res)
}

/// Planes `from..from + 4` of a plane-major layer as RGBA texels (missing planes 0).
fn planes(layer: &[u8], res: usize, count: usize, from: usize) -> Vec<[u8; 4]> {
    let n = res * res;
    (0..n)
        .map(|i| std::array::from_fn(|c| if from + c < count { layer[(from + c) * n + i] } else { 0 }))
        .collect()
}

pub fn textures(map: &Map, terrain: &rsf_physics::Terrain) -> Res<MapTextures> {
    let splat = map.layer("splat").ok_or("map has no splat layer")?;
    let sres = side(splat.len(), 8).ok_or("splat layer is not 8 square planes")?;
    let biome = map.layer("biome").ok_or("map has no biome layer")?;
    let (bplanes, bres) =
        rustmap_format::layers::biome_planes(biome.len()).ok_or("biome layer size")?;
    let alpha = match map.layer("alpha").and_then(|l| Some((l, side(l.len(), 1)?))) {
        Some((l, res)) => rgba("Terrain_Alpha", res, l.iter().map(|&a| [0, 0, 0, a]).collect()),
        None => rgba("Terrain_Alpha", 1, vec![[0, 0, 0, 255]]),
    };
    let (nres, normals) = normal_texture(terrain);
    Ok(MapTextures {
        control0: rgba("Terrain_Control0", sres, planes(splat, sres, 8, 0)),
        control1: rgba("Terrain_Control1", sres, planes(splat, sres, 8, 4)),
        biome: with_mips(rgba("Terrain_Biome", bres, planes(biome, bres, bplanes, 0))),
        alpha,
        normal: rgba("Terrain_Normal", nres, normals),
    })
}

/// The rendered terrain ("terrain" layer, else "height") as a Unity-space triangle list.
pub fn mesh(map: &Map) -> Res<(Vec<Vertex>, Vec<u32>)> {
    let layer = map
        .layer("terrain")
        .or_else(|| map.layer("height"))
        .ok_or("map has no terrain layer")?;
    let res = side(layer.len(), 2).ok_or("terrain layer is not square")?;
    let size = map.world.size as f32;
    let cell = size / (res - 1) as f32;
    let shorts = layer.as_chunks::<2>().0;
    let vertices = (0..res * res)
        .map(|i| {
            let (x, z) = (i % res, i / res);
            let y = POSITION_Y + i16::from_le_bytes(shorts[i]) as f32 * SHORT_2_FLOAT * SIZE_Y;
            let uv = [x as f32 / (res - 1) as f32, z as f32 / (res - 1) as f32, 0.0, 0.0];
            Vertex {
                pos: [x as f32 * cell - size * 0.5, y, z as f32 * cell - size * 0.5],
                normal: [0.0, 1.0, 0.0],
                tangent: [1.0, 0.0, 0.0, -1.0],
                uv: [uv, uv, [0.0; 4], [0.0; 4]],
                color: [1.0; 4],
            }
        })
        .collect();
    let mut indices = Vec::with_capacity((res - 1) * (res - 1) * 6);
    for z in 0..res - 1 {
        for x in 0..res - 1 {
            let i = |dx: usize, dz: usize| ((z + dz) * res + x + dx) as u32;
            // Clockwise seen from above (Unity's front faces).
            indices.extend_from_slice(&[i(0, 0), i(1, 1), i(1, 0), i(0, 0), i(0, 1), i(1, 1)]);
        }
    }
    Ok((vertices, indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_mips_reach_one_texel() {
        let img = with_mips(rgba("t", 4, vec![[255, 0, 0, 0]; 16]));
        assert_eq!(img.mips, 3);
        assert_eq!(img.data.len(), (16 + 4 + 1) * 4);
        assert_eq!(&img.data[img.data.len() - 4..], &[255, 0, 0, 0]);
    }
}
