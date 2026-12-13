//! A headless wgpu device (DX12: the hardware adapter or WARP, matching the reference side),
//! texture upload from scene images, and render-target readback.

use crate::assets::Res;
use crate::scene::{Image, ImageKind, Target};
use rsf_assets::upload::GpuFormat;

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter: String,
}

pub fn create(warp: bool) -> Res<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: warp,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))?;
    let name = adapter.get_info().name;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("shader-oracle"),
        required_features: wgpu::Features::TEXTURE_COMPRESSION_BC
            | wgpu::Features::FLOAT32_FILTERABLE,
        // Four Rgba32Float targets need 64 bytes per sample; take what the adapter offers.
        required_limits: adapter.limits(),
        ..Default::default()
    }))?;
    Ok(Gpu {
        device,
        queue,
        adapter: name,
    })
}

pub fn format(f: GpuFormat, srgb: bool) -> wgpu::TextureFormat {
    use wgpu::TextureFormat as T;
    match (f, srgb) {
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

pub fn texture_view(g: &Gpu, img: &Image) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: img
            .width
            .next_multiple_of(if img.format.block_bytes().is_some() {
                4
            } else {
                1
            }),
        height: img
            .height
            .next_multiple_of(if img.format.block_bytes().is_some() {
                4
            } else {
                1
            }),
        depth_or_array_layers: img.layers,
    };
    let t = g.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(&img.name),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: if img.kind == ImageKind::Volume { wgpu::TextureDimension::D3 } else { wgpu::TextureDimension::D2 },
        format: format(img.format, img.srgb),
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    g.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &t,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &img.data[..img.layer_bytes() * img.layers as usize],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(img.row_pitch()),
            rows_per_image: Some(img.rows()),
        },
        size,
    );
    t.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(match img.kind {
            ImageKind::D2 => wgpu::TextureViewDimension::D2,
            ImageKind::Cube => wgpu::TextureViewDimension::Cube,
            ImageKind::Array => wgpu::TextureViewDimension::D2Array,
            ImageKind::Volume => wgpu::TextureViewDimension::D3,
        }),
        ..Default::default()
    })
}

/// Point sampling, repeat, top mip only (as the reference side).
pub fn sampler(g: &Gpu) -> wgpu::Sampler {
    g.device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        lod_min_clamp: 0.0,
        lod_max_clamp: 0.0,
        ..Default::default()
    })
}

pub fn readback(g: &Gpu, t: &wgpu::Texture, width: u32, height: u32) -> Res<Target> {
    let row = (width * 16).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = g.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        t.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    g.queue.submit([enc.finish()]);
    let slice = buf.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    g.device.poll(wgpu::PollType::wait_indefinitely())?;
    let data = slice
        .get_mapped_range()
        .map_err(|e| format!("map readback: {e:?}"))?;
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height as usize {
        let r = &data[y * row as usize..y * row as usize + width as usize * 16];
        pixels.extend(r.as_chunks::<16>().0.iter().map(|p| {
            let f = |i: usize| f32::from_le_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]);
            [f(0), f(4), f(8), f(12)]
        }));
    }
    Ok(Target {
        width,
        height,
        pixels,
    })
}
