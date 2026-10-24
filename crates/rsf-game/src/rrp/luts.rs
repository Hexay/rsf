//! RRP's lighting LUTs from the client's `resources.assets` (`RustRenderPipelineSettings`'
//! textures): `pfgd_ggx` (preintegrated GGX FGD) and `EnvBrdfLut` (foliage's EnvBRDF).

use super::RrpInputs;
use crate::assets::AssetDb;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use rsf_assets::upload::{GpuFormat, GpuTexture};

/// 32-bit float formats are not filterable without an optional feature; the LUTs are sampled
/// bilinearly, so they go up as half floats.
fn filterable(mut t: GpuTexture) -> GpuTexture {
    let half = match t.format {
        GpuFormat::R32f => GpuFormat::R16f,
        GpuFormat::Rg32f => GpuFormat::Rg16f,
        GpuFormat::Rgba32f => GpuFormat::Rgba16f,
        _ => return t,
    };
    t.data = t
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|b| half::f16::from_f32(f32::from_le_bytes(*b)).to_le_bytes())
        .collect();
    t.format = half;
    t
}

fn lut_image(t: GpuTexture) -> Image {
    let mut img = crate::texture::to_image(filterable(t));
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

pub fn load_luts(db: Res<AssetDb>, mut images: ResMut<Assets<Image>>, mut inputs: ResMut<RrpInputs>) {
    let data = match rsf_assets::loose::resources_assets() {
        Ok(d) => d,
        Err(e) => {
            error!("rrp: {e}; deferred lighting stays off");
            return;
        }
    };
    let mut load = |name: &str| match rsf_assets::loose::texture(db.res, &data, name) {
        Ok(t) => {
            info!("rrp: {name} {}x{} {:?}", t.width, t.height, t.format);
            Some(images.add(lut_image(t)))
        }
        Err(e) => {
            error!("rrp: {name}: {e}");
            None
        }
    };
    inputs.pfgd = load("pfgd_ggx");
    inputs.env_brdf = load("EnvBrdfLut");
}
