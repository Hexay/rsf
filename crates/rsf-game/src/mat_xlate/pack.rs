//! The conversion pass of the translated G-buffer path: vanilla's four targets, in vanilla's
//! formats, into the packed `Rgba32Uint` G-buffer (`assets/shaders/xlate_gbuffer_pack.wgsl`).
//! Bevy-free: shader-oracle compiles this file too. docs/client/MATERIALS-XLATE.md § Conversion.

use rsf_shader_xlate::gpu::wgpu;

/// Vanilla's G-buffer formats, RT0..RT3.
pub const TARGETS: [wgpu::TextureFormat; 4] = [
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Rgb10a2Unorm,
    wgpu::TextureFormat::Rgba16Float,
];
pub const PACKED: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;

const SHADER: &str = include_str!("../../assets/shaders/xlate_gbuffer_pack.wgsl");

fn raw(format: wgpu::TextureFormat) -> wgpu::TextureFormat {
    format.remove_srgb_suffix()
}

/// The four targets a translated pass draws into before they are packed.
pub struct Intermediate {
    pub size: (u32, u32),
    /// Attachments, in [`TARGETS`]' formats.
    pub draw: [wgpu::TextureView; 4],
    /// The same texels as the pack pass reads them (sRGB targets as their stored bytes).
    read: [wgpu::TextureView; 4],
}

impl Intermediate {
    pub fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let textures = TARGETS.map(|format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("xlate gbuffer"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[raw(format)],
            })
        });
        let view = |i: usize, format| {
            textures[i].create_view(&wgpu::TextureViewDescriptor {
                format: Some(format),
                ..Default::default()
            })
        };
        Self {
            size,
            draw: [0, 1, 2, 3].map(|i| view(i, TARGETS[i])),
            read: [0, 1, 2, 3].map(|i| view(i, raw(TARGETS[i]))),
        }
    }

    /// Attachments that clear every target to zero (the pack pass skips zero texels).
    pub fn attachments(&self) -> [Option<wgpu::RenderPassColorAttachment<'_>>; 4] {
        [0, 1, 2, 3].map(|i| {
            Some(wgpu::RenderPassColorAttachment {
                view: &self.draw[i],
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })
        })
    }
}

pub struct Packer {
    pipeline: wgpu::RenderPipeline,
}

impl Packer {
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("xlate gbuffer pack"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("xlate gbuffer pack"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(PACKED.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline }
    }

    /// Packs the texels `from` holds into `packed` (an `Rgba32Uint` attachment, kept elsewhere).
    pub fn pack(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        from: &Intermediate,
        packed: &wgpu::TextureView,
    ) {
        let entries = [0, 1, 2, 3].map(|i| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: wgpu::BindingResource::TextureView(&from.read[i]),
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("xlate gbuffer pack"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("xlate gbuffer pack"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: packed,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.pipeline);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }
}
