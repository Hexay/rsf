//! The clouds' GPU images: the install's noise volumes (read at run time, never stored), the
//! kernels' storage targets, and the march / upscale targets kept at the camera's cloud sizes
//! (`temporal::full_size`).

use super::render::CloudImages;
use super::temporal::{full_size, low_size};
use super::{FAR_FIELD_SIZE, SHADOW_SIZE, WEATHER_SIZE};
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::storage::ShaderBuffer;
use rsf_assets::sky::clouds::{CloudData, noise_texture};

#[derive(Resource)]
pub struct CloudImageSet {
    pub handles: CloudImages,
    pub ambient: Handle<ShaderBuffer>,
    /// March output size (one texel per block).
    pub size: UVec2,
    /// Upscaled image size.
    pub full: UVec2,
}

/// A storage target the kernels write and the composite samples (bilinear, clamped); also a copy
/// source/destination for the upscale history.
fn storage(w: u32, h: u32, format: TextureFormat) -> Image {
    let size = Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 };
    let mut img = Image::new_uninit(size, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
    img.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
        | TextureUsages::STORAGE_BINDING
        | TextureUsages::COPY_SRC
        | TextureUsages::COPY_DST;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    img
}

fn noise(res: &rsf_assets::Resolver<'_>, at: Option<(rsf_assets::SectionId, i64)>, what: &str) -> Result<Image, String> {
    let n = noise_texture(res, at.ok_or(format!("no {what}"))?).map_err(|e| e.to_string())?;
    let (dim, depth) = if n.depth > 1 { (TextureDimension::D3, n.depth) } else { (TextureDimension::D2, 1) };
    let size = Extent3d { width: n.width, height: n.height, depth_or_array_layers: depth };
    let mips = n.mips.len() as u32;
    let mut img = Image::new(size, dim, n.mips.concat(), TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    img.texture_descriptor.mip_level_count = mips;
    Ok(img)
}

pub fn load_images(res: &rsf_assets::Resolver<'_>, data: &CloudData, images: &mut Assets<Image>) -> Result<CloudImageSet, String> {
    let half = TextureFormat::Rgba16Float;
    let handles = CloudImages {
        maps: std::array::from_fn(|_| images.add(storage(WEATHER_SIZE, WEATHER_SIZE, half))),
        weather: images.add(storage(WEATHER_SIZE, WEATHER_SIZE, half)),
        cirrus: images.add(storage(WEATHER_SIZE, WEATHER_SIZE, half)),
        shadow: images.add(storage(SHADOW_SIZE, SHADOW_SIZE, half)),
        far_field: images.add(storage(FAR_FIELD_SIZE, FAR_FIELD_SIZE, half)),
        cloud: images.add(storage(8, 8, half)),
        depth: images.add(storage(8, 8, TextureFormat::R32Float)),
        upscaled: images.add(storage(8, 8, half)),
        prev: images.add(storage(8, 8, half)),
        detail_noise: images.add(noise(res, data.detail_noise, "DetailNoise")?),
        blue_noise: images.add(noise(res, data.blue_noise, "BlueNoise")?),
    };
    Ok(CloudImageSet { handles, ambient: Handle::default(), size: UVec2::splat(2), full: UVec2::splat(8) })
}

/// Keeps the march and upscale targets at the camera viewport's cloud sizes; the ambient buffer
/// is the dome's (`dome::spawn_dome`), so both read what the kernel writes.
pub fn fit_images(
    set: Option<ResMut<CloudImageSet>>,
    cams: Query<&Camera, With<Camera3d>>,
    domes: Query<&MeshMaterial3d<crate::sky::dome::SkyMaterial>>,
    materials: Res<Assets<crate::sky::dome::SkyMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(mut set) = set else { return };
    if set.ambient == Handle::default()
        && let Some(m) = domes.iter().next().and_then(|h| materials.get(&h.0))
    {
        set.ambient = m.cloud_ambient.clone();
    }
    let Some(vp) = cams.iter().next().and_then(|c| c.physical_viewport_size()) else { return };
    let full = full_size(vp);
    if full == set.full {
        return;
    }
    let low = low_size(full);
    (set.full, set.size) = (full, low);
    let h = set.handles.clone();
    let half = TextureFormat::Rgba16Float;
    let _ = images.insert(&h.cloud, storage(low.x, low.y, half));
    let _ = images.insert(&h.depth, storage(low.x, low.y, TextureFormat::R32Float));
    let _ = images.insert(&h.upscaled, storage(full.x, full.y, half));
    let _ = images.insert(&h.prev, storage(full.x, full.y, half));
}
