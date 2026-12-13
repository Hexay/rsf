//! Unity's built-in default textures (`white`, `black`, `bump`, `red`, `linearGray`, gray), one
//! texel each, in every dimension a translated pass can ask for.

use rsf_shader_xlate::gpu::wgpu;
use std::collections::HashMap;
use wgpu::util::DeviceExt;

const GRAY: &str = "gray";
/// (name, texel, sRGB): the values shader-oracle's `textures::builtin` binds.
const TEXELS: [(&str, [u8; 4], bool); 6] = [
    ("white", [255; 4], false),
    ("black", [0; 4], false),
    ("bump", [128, 128, 255, 255], false),
    ("red", [255, 0, 0, 255], false),
    ("linearGray", [128; 4], false),
    (GRAY, [128, 128, 128, 255], true),
];
/// Unity `TextureDimension`: 2D, 3D, cube, 2D array.
const DIMS: [i32; 4] = [2, 3, 4, 5];

pub struct Defaults(HashMap<(&'static str, i32), wgpu::TextureView>);

fn texture(device: &wgpu::Device, queue: &wgpu::Queue, texel: [u8; 4], srgb: bool, dim: i32) -> wgpu::TextureView {
    let layers = if dim == 4 { 6 } else { 1 };
    let t = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("mat_xlate default"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: if dim == 3 { wgpu::TextureDimension::D3 } else { wgpu::TextureDimension::D2 },
            format: if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm },
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        Default::default(),
        &texel.repeat(layers as usize), // as-ok: 1 or 6
    );
    t.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(match dim {
            3 => wgpu::TextureViewDimension::D3,
            4 => wgpu::TextureViewDimension::Cube,
            5 => wgpu::TextureViewDimension::D2Array,
            _ => wgpu::TextureViewDimension::D2,
        }),
        ..Default::default()
    })
}

impl Defaults {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let all = TEXELS.iter().flat_map(|t| DIMS.map(|dim| (t, dim)));
        Self(all.map(|((name, texel, srgb), dim)| ((*name, dim), texture(device, queue, *texel, *srgb, dim))).collect())
    }

    /// Unity's default `name` (anything unknown is gray) in dimension `dim`.
    pub fn view(&self, name: &str, dim: i32) -> Option<&wgpu::TextureView> {
        let known = TEXELS.iter().map(|t| t.0).find(|n| *n == name).unwrap_or(GRAY);
        self.0.get(&(known, dim))
    }
}
