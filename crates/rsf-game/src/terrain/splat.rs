//! The `.map`'s per-texel layers as GPU textures in the client's layout
//! (`TerrainSplatMap`/`TerrainBiomeMap`/`TerrainAlphaMap`): two RGBA8 control maps for the
//! eight splats (0-3 Dirt Snow Sand Rock, 4-7 Grass Forest Stones Gravel), an RGBA8 biome map
//! (Arid Temperate Tundra Arctic; Jungle is not in the client's texture either) and the alpha
//! (holes) map, and the height map's normal texture. Rows are stored south first, matching
//! UV0 = normalised map position.

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

pub struct LayerImages {
    pub control0: Image,
    pub control1: Image,
    pub biome: Image,
    /// None when the map has no alpha layer or no holes in it.
    pub alpha: Option<Image>,
    /// `Terrain_Normal` (rsf-physics `normal_texture`): G = z, A = x.
    pub normal: Image,
}

fn clamped_linear(mut image: Image) -> Image {
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..Default::default()
    });
    image
}

fn rgba(res: usize, data: Vec<u8>) -> Image {
    clamped_linear(Image::new(
        Extent3d {
            width: res as u32,
            height: res as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    ))
}

/// Square side of a plane-major layer of `planes` bytes per texel.
fn side(len: usize, planes: usize) -> Option<usize> {
    let px = len / planes.max(1);
    let res = (px as f64).sqrt().round() as usize;
    (res > 0 && res * res * planes == len).then_some(res)
}

/// Interleaves planes `from..from + 4` (missing ones zero) into RGBA8.
fn interleave(layer: &[u8], res: usize, planes: usize, from: usize) -> Vec<u8> {
    let n = res * res;
    let mut out = vec![0u8; n * 4];
    for c in 0..4 {
        let p = from + c;
        if p >= planes {
            continue;
        }
        for (i, v) in layer[p * n..(p + 1) * n].iter().enumerate() {
            out[i * 4 + c] = *v;
        }
    }
    out
}

pub fn layer_images(map: &rustmap_format::Map) -> LayerImages {
    let splat = map
        .layer("splat")
        .and_then(|l| Some((l, side(l.len(), 8)?)));
    let (control0, control1) = match splat {
        Some((l, res)) => (
            rgba(res, interleave(l, res, 8, 0)),
            rgba(res, interleave(l, res, 8, 4)),
        ),
        // All dirt.
        None => (rgba(1, vec![255, 0, 0, 0]), rgba(1, vec![0; 4])),
    };
    let biome = map
        .layer("biome")
        .and_then(|l| {
            let (planes, res) = rustmap_format::layers::biome_planes(l.len())?;
            Some(rgba(res, interleave(l, res, planes, 0)))
        })
        // All temperate.
        .unwrap_or_else(|| rgba(1, vec![0, 255, 0, 0]));
    let alpha = map
        .layer("alpha")
        .filter(|l| l.iter().any(|&a| a < 128))
        .and_then(|l| {
            let res = side(l.len(), 1)?;
            Some(rgba(
                res,
                l.iter().flat_map(|&a| [255, 255, 255, a]).collect(),
            ))
        });
    let normal = match rsf_physics::Terrain::from_map(map) {
        Ok(t) => {
            let (res, texels) = rsf_physics::terrain::normal_texture::normal_texture(&t);
            rgba(res, texels.into_flattened())
        }
        Err(_) => rgba(1, vec![128; 4]),
    };
    LayerImages {
        control0,
        control1,
        biome,
        alpha,
        normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planes_interleave_into_channels() {
        // 2x2, 8 planes: plane p holds value p * 10 + texel.
        let layer: Vec<u8> = (0..8)
            .flat_map(|p| (0..4).map(move |i| p * 10 + i))
            .collect();
        assert_eq!(side(layer.len(), 8), Some(2));
        let c1 = interleave(&layer, 2, 8, 4);
        assert_eq!(&c1[4..8], &[41, 51, 61, 71], "texel 1 of planes 4-7");
        let partial = interleave(&layer[..4 * 2], 2, 2, 0);
        assert_eq!(&partial[0..4], &[0, 10, 0, 0]);
    }
}
