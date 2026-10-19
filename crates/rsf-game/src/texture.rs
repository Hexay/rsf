//! `rsf_assets::upload::GpuTexture` -> Bevy `Image`: wgpu format, full mip chain, layer-major
//! data, and a sampler from Unity's texture settings.

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{
    Extent3d, TextureDataOrder, TextureDimension, TextureFormat, TextureUsages,
    TextureViewDescriptor, TextureViewDimension,
};
use rsf_assets::typed::TextureSettings;
use rsf_assets::upload::{GpuFormat, GpuTexture, Kind};

pub fn wgpu_format(format: GpuFormat, srgb: bool) -> TextureFormat {
    use TextureFormat as T;
    match (format, srgb) {
        (GpuFormat::Bc1, false) => T::Bc1RgbaUnorm,
        (GpuFormat::Bc1, true) => T::Bc1RgbaUnormSrgb,
        (GpuFormat::Bc3, false) => T::Bc3RgbaUnorm,
        (GpuFormat::Bc3, true) => T::Bc3RgbaUnormSrgb,
        (GpuFormat::Bc4, _) => T::Bc4RUnorm,
        (GpuFormat::Bc5, _) => T::Bc5RgUnorm,
        (GpuFormat::Bc6h, _) => T::Bc6hRgbUfloat,
        (GpuFormat::Bc7, false) => T::Bc7RgbaUnorm,
        (GpuFormat::Bc7, true) => T::Bc7RgbaUnormSrgb,
        (GpuFormat::Rgba8, false) => T::Rgba8Unorm,
        (GpuFormat::Rgba8, true) => T::Rgba8UnormSrgb,
        (GpuFormat::R8, _) => T::R8Unorm,
        (GpuFormat::Rg8, _) => T::Rg8Unorm,
        (GpuFormat::R16f, _) => T::R16Float,
        (GpuFormat::Rg16f, _) => T::Rg16Float,
        (GpuFormat::Rgba16f, _) => T::Rgba16Float,
        (GpuFormat::R32f, _) => T::R32Float,
        (GpuFormat::Rg32f, _) => T::Rg32Float,
        (GpuFormat::Rgba32f, _) => T::Rgba32Float,
    }
}

fn address(wrap: i32) -> ImageAddressMode {
    match wrap {
        1 => ImageAddressMode::ClampToEdge,
        // 3 is MirrorOnce, which wgpu lacks.
        2 | 3 => ImageAddressMode::MirrorRepeat,
        _ => ImageAddressMode::Repeat,
    }
}

/// Unity filter 0 point, 1 bilinear, 2 trilinear; anisotropy needs every filter linear.
pub fn sampler(s: &TextureSettings) -> ImageSamplerDescriptor {
    let (filter, mip) = match s.filter_mode {
        0 => (ImageFilterMode::Nearest, ImageFilterMode::Nearest),
        1 => (ImageFilterMode::Linear, ImageFilterMode::Nearest),
        _ => (ImageFilterMode::Linear, ImageFilterMode::Linear),
    };
    let trilinear = s.filter_mode >= 2;
    ImageSamplerDescriptor {
        address_mode_u: address(s.wrap_u),
        address_mode_v: address(s.wrap_v),
        address_mode_w: address(s.wrap_w),
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: mip,
        anisotropy_clamp: if trilinear {
            s.aniso.clamp(1, 16) as u16
        } else {
            1
        },
        ..Default::default()
    }
}

/// 1x1 white with a repeating, filtered sampler: the albedo of materials that have none.
pub fn white_image() -> Image {
    let mut image = Image::new_fill(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255, 255, 255, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..Default::default()
    });
    image
}

/// Moves the texture's bytes into an `Image` (dropped from the main world after upload).
pub fn to_image(t: GpuTexture) -> Image {
    let format = wgpu_format(t.format, t.srgb);
    let size = Extent3d {
        width: t.width,
        height: t.height,
        depth_or_array_layers: t.layers,
    };
    let mut image = Image::new_uninit(
        size,
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(t.data);
    image.data_order = TextureDataOrder::LayerMajor;
    image.texture_descriptor.mip_level_count = t.mips;
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    image.sampler = ImageSampler::Descriptor(sampler(&t.settings));
    let view = match t.kind {
        Kind::D2 => None,
        Kind::Cube => Some(TextureViewDimension::Cube),
        Kind::Array => Some(TextureViewDimension::D2Array),
    };
    image.texture_view_descriptor = view.map(|dimension| TextureViewDescriptor {
        dimension: Some(dimension),
        ..Default::default()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(filter_mode: i32, aniso: i32, wrap: i32) -> TextureSettings {
        TextureSettings {
            filter_mode,
            aniso,
            mip_bias: 0.0,
            wrap_u: wrap,
            wrap_v: 1,
            wrap_w: 0,
        }
    }

    #[test]
    fn sampler_follows_unity_settings() {
        let s = sampler(&settings(2, 8, 0));
        assert_eq!(s.anisotropy_clamp, 8);
        assert_eq!(s.mipmap_filter, ImageFilterMode::Linear);
        assert_eq!(
            (s.address_mode_u, s.address_mode_v),
            (ImageAddressMode::Repeat, ImageAddressMode::ClampToEdge)
        );
        let s = sampler(&settings(1, 8, 2));
        assert_eq!(
            s.anisotropy_clamp, 1,
            "anisotropy needs a linear mip filter"
        );
        assert_eq!(s.address_mode_u, ImageAddressMode::MirrorRepeat);
        assert_eq!(
            sampler(&settings(0, 0, 0)).mag_filter,
            ImageFilterMode::Nearest
        );
    }

    #[test]
    fn srgb_picks_the_srgb_twin() {
        assert_eq!(
            wgpu_format(GpuFormat::Bc7, true),
            TextureFormat::Bc7RgbaUnormSrgb
        );
        assert_eq!(
            wgpu_format(GpuFormat::Bc3, false),
            TextureFormat::Bc3RgbaUnorm
        );
        assert_eq!(wgpu_format(GpuFormat::Bc5, true), TextureFormat::Bc5RgUnorm);
    }
}
