//! The translated side: each step's `rsf_shader_xlate` pass on a wgpu device, reading either the
//! reference's outputs of earlier steps (each step judged alone) or its own (errors accumulate).

use super::chain::{Step, Tex};
use crate::assets::Res;
use crate::ours::gpu::{self as ours, texture_view};
use crate::scene::{Image, Target};
use half::f16;
use rsf_shader_xlate::Pass;
use rsf_shader_xlate::gpu::{Caps, Inputs, PassPipeline, Route, SamplerSpec};
use std::collections::HashMap;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub struct Gpu {
    pub gpu: ours::Gpu,
    pub caps: Caps,
}

/// A device on `backends`; DX12 with the given compiler.
pub fn create(backends: wgpu::Backends, compiler: Option<wgpu::Dx12Compiler>) -> Res<Gpu> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    let fxc = matches!(compiler, Some(wgpu::Dx12Compiler::Fxc));
    if let Some(c) = compiler {
        desc.backend_options.dx12.shader_compiler = c;
    }
    let adapter = pollster::block_on(wgpu::Instance::new(desc).request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))?;
    let info = adapter.get_info();
    let passthrough = info.backend == wgpu::Backend::Vulkan
        && adapter.features().contains(wgpu::Features::PASSTHROUGH_SHADERS);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("xlate-post"),
        required_features: (adapter.features()
            & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::FLOAT32_FILTERABLE | wgpu::Features::PRIMITIVE_INDEX))
            | if passthrough { wgpu::Features::PASSTHROUGH_SHADERS } else { wgpu::Features::empty() },
        required_limits: adapter.limits(),
        // SAFETY: passthrough modules are only vkd3d's output for shaders this tool translated.
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        ..Default::default()
    }))?;
    Ok(Gpu {
        gpu: ours::Gpu {
            device,
            queue,
            adapter: info.name,
        },
        caps: Caps {
            backend: info.backend,
            passthrough,
            dx12_fxc: fxc,
        },
    })
}

fn readback(g: &ours::Gpu, t: &wgpu::Texture, (width, height): (u32, u32)) -> Res<Target> {
    let row = (width * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * height),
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
        t.size(),
    );
    g.queue.submit([enc.finish()]);
    let slice = buf.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    g.device.poll(wgpu::PollType::wait_indefinitely())?;
    let data = slice.get_mapped_range().map_err(|e| format!("map readback: {e:?}"))?;
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height as usize {
        let r = &data[y * row as usize..y * row as usize + width as usize * 8];
        pixels.extend(r.as_chunks::<8>().0.iter().map(|p| {
            [0, 2, 4, 6].map(|i| f16::from_le_bytes([p[i], p[i + 1]]).to_f32())
        }));
    }
    Ok(Target {
        width,
        height,
        pixels,
    })
}

/// One step's draw; the routes its stages took and the output.
fn draw(
    g: &Gpu,
    pass: &Pass,
    step: &Step,
    views: &HashMap<Tex, wgpu::TextureView>,
    prefer_spirv: bool,
) -> Res<([Route; 2], wgpu::Texture)> {
    let device = &g.gpu.device;
    let pipeline = PassPipeline::new(device, pass.clone(), &[FORMAT], &g.caps, prefer_spirv, step.label)?;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(step.label),
        size: wgpu::Extent3d {
            width: step.size.0,
            height: step.size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let white = views.get(&Tex::White).ok_or("no white input")?;
    let texture = |name: &str| {
        let (_, id) = step.inputs.iter().find(|(n, _)| *n == name)?;
        Some((views.get(id)?, SamplerSpec::LINEAR_CLAMP))
    };
    let inputs = Inputs {
        globals: &|n| super::global(step, n),
        texture: &texture,
        white,
        sampler: None,
    };
    let mut enc = device.create_command_encoder(&Default::default());
    pipeline.draw(device, &mut enc, &inputs, &[&target.create_view(&Default::default())], step.label)?;
    g.gpu.queue.submit([enc.finish()]);
    Ok((pipeline.routes, target))
}

/// Every step's routes and output (Err = it did not build or validate). `chained`: later steps
/// read this side's outputs, not the reference's.
pub fn run(
    g: &Gpu,
    passes: &[Pass],
    steps: &[Step],
    inputs: &HashMap<Tex, Image>,
    reference: &[Target],
    prefer_spirv: bool,
    chained: bool,
) -> Vec<Result<([Route; 2], Target), String>> {
    let mut views: HashMap<Tex, wgpu::TextureView> =
        inputs.iter().map(|(tex, img)| (*tex, texture_view(&g.gpu, img))).collect();
    let mut out = Vec::new();
    for ((step, pass), want) in steps.iter().zip(passes).zip(reference) {
        let scope = g.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let drawn = draw(g, pass, step, &views, prefer_spirv).map_err(|e| e.to_string());
        let invalid = pollster::block_on(scope.pop()).map(|e| e.to_string());
        let result = match (drawn, invalid) {
            (_, Some(e)) | (Err(e), None) => Err(e.lines().take(6).collect::<Vec<_>>().join(" | ")),
            (Ok((routes, target)), None) => readback(&g.gpu, &target, step.size)
                .map(|t| (routes, target, t))
                .map_err(|e| e.to_string()),
        };
        let own = result.as_ref().ok().filter(|_| chained).map(|(_, target, _)| target.create_view(&Default::default()));
        let next = own.unwrap_or_else(|| texture_view(&g.gpu, &super::inputs::from_target(step.label, want)));
        views.insert(step.output, next);
        out.push(result.map(|(routes, _, t)| (routes, t)));
    }
    out
}
