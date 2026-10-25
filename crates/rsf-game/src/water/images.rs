//! GPU images for the ocean: the shore map and terrain heights (clamped), the two-layer wave
//! arrays (repeating, rewritten every frame), and stand-ins for missing install textures.

use super::field::LAYER_BYTES;
use super::shore::ShoreMap;
use super::sim::SIZE;
use crate::terrain::heights::Heights;
use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use half::f16;

fn sampler(address: ImageAddressMode) -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: address,
        address_mode_v: address,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..Default::default()
    })
}

fn image(size: u32, layers: u32, format: TextureFormat, data: Vec<u8>, address: ImageAddressMode) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: layers,
        },
        TextureDimension::D2,
        data,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = sampler(address);
    img
}

fn halves(values: impl Iterator<Item = f32>) -> Vec<u8> {
    values.flat_map(|v| f16::from_f32(v).to_le_bytes()).collect()
}

pub fn shore_image(m: &ShoreMap) -> Image {
    let data = halves(m.texels.iter().flatten().copied());
    image(m.size as u32, 1, TextureFormat::Rgba16Float, data, ImageAddressMode::ClampToEdge)
}

/// Unity heights per terrain vertex (row z); the shader maps vertex positions to texel centres.
pub fn height_image(h: &Heights) -> Image {
    let data = halves(h.y.iter().copied());
    image(h.res as u32, 1, TextureFormat::R16Float, data, ImageAddressMode::ClampToEdge)
}

/// A flat (all zero) two-layer wave array, until the first frame is written. Its bytes stay in
/// the main world: `animate_waves` rewrites them in place and pass dumps read them.
pub fn wave_array() -> Image {
    let mut img = image(
        SIZE as u32,
        2,
        TextureFormat::Rgba16Float,
        vec![0; LAYER_BYTES * 2],
        ImageAddressMode::Repeat,
    );
    img.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..Default::default()
    });
    img.asset_usage = RenderAssetUsages::all();
    img
}

/// Black 1x1 cube: the sky probe until the first reflection is built.
pub fn black_cube() -> Image {
    let mut img = image(1, 6, TextureFormat::Rgba16Float, vec![0; 6 * 8], ImageAddressMode::ClampToEdge);
    img.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..Default::default()
    });
    img
}

/// 1x1 stand-in: `rgba` bytes, repeating.
pub fn solid(rgba: [u8; 4]) -> Image {
    image(1, 1, TextureFormat::Rgba8Unorm, rgba.to_vec(), ImageAddressMode::Repeat)
}
