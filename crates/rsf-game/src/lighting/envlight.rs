//! Image-based light standing in for TOD's sky reflection probe: the CPU sky cubemap with a
//! box-filtered mip chain as the specular map (roughness picks the mip), and its most blurred
//! level as the diffuse map, which Rust adds to the flat ambient (GlobalAmbientLight).

use crate::sky::envmap::FACE;
use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};

fn f16_bits(v: f32) -> u16 {
    let b = v.clamp(0.0, 65_504.0).to_bits();
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    if exp <= 0 {
        0
    } else {
        ((exp as u32) << 10 | (b >> 13) & 0x3ff) as u16
    }
}

fn cube(size: u32, mips: u32, rgba: Vec<f32>) -> Image {
    // Image::new checks the length of one mip level; the full chain goes in afterwards.
    let mut image = Image::new_fill(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        &[0; 8],
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(
        rgba.iter()
            .flat_map(|v| f16_bits(*v).to_le_bytes())
            .collect(),
    );
    image.texture_descriptor.mip_level_count = mips;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..Default::default()
    });
    image
}

/// One face's next mip: 2x2 box average.
fn half(src: &[f32], size: usize) -> Vec<f32> {
    let n = size / 2;
    let mut out = vec![0.0; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            for c in 0..4 {
                let at = |xx: usize, yy: usize| src[(yy * size + xx) * 4 + c];
                out[(y * n + x) * 4 + c] = 0.25
                    * (at(2 * x, 2 * y)
                        + at(2 * x + 1, 2 * y)
                        + at(2 * x, 2 * y + 1)
                        + at(2 * x + 1, 2 * y + 1));
            }
        }
    }
    out
}

/// Each face's box-filtered mip chain, largest first.
fn chains(texels: &[f32]) -> Vec<Vec<Vec<f32>>> {
    let face_len = (FACE * FACE * 4) as usize;
    texels
        .chunks_exact(face_len)
        .map(|face| {
            let mut levels = vec![face.to_vec()];
            let mut size = FACE as usize;
            while size > 1 {
                levels.push(half(&levels[levels.len() - 1], size));
                size /= 2;
            }
            levels
        })
        .collect()
}

/// Specular cubemap (all mips, layer-major) from `envmap::texels`.
pub fn specular(texels: &[f32]) -> Image {
    let mips = FACE.trailing_zeros() + 1;
    cube(FACE, mips, chains(texels).concat().concat())
}

/// Face size of the diffuse probe term: Unity's 128 px reflection probe at mip 6.
const DIFFUSE_FACE: u32 = 2;

/// The probe term of Rust's indirect diffuse: its deferred pixel shaders add the reflection
/// probe's most blurred mip to the ambient SH before multiplying by albedo
/// (`docs/client/SKY.md`).
pub fn diffuse(texels: &[f32]) -> Image {
    let mip = (FACE / DIFFUSE_FACE).trailing_zeros() as usize;
    let faces: Vec<f32> = chains(texels).iter().flat_map(|c| c[mip].clone()).collect();
    cube(DIFFUSE_FACE, 1, faces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mip_chain_has_every_level() {
        let texels = vec![1.0; (FACE * FACE * 4 * 6) as usize];
        let img = specular(&texels);
        let per_face: u32 = (0..7).map(|m| (FACE >> m).max(1).pow(2)).sum();
        assert_eq!(
            img.data.as_ref().map(Vec::len),
            Some((per_face * 6 * 8) as usize)
        );
        assert_eq!(f16_bits(1.0), 0x3c00);
        let d = diffuse(&texels);
        assert_eq!(d.data.as_ref().map(Vec::len), Some(2 * 2 * 6 * 8));
    }
}
