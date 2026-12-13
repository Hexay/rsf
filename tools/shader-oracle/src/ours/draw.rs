//! One draw of a WGSL module (`vs_main`/`fs_main`) over the scene quad into float targets. The
//! bind group layouts come from the module's own globals (naga), so the oracle's WGSL decides
//! its bindings; uniforms and textures are supplied by `(group, binding)`.

use super::gpu::{Gpu, readback, sampler, texture_view};
use crate::assets::Res;
use crate::scene::{Image, ImageKind, Target, Vertex};
use std::collections::BTreeMap;
use wgpu::naga;
use wgpu::util::DeviceExt;

pub struct Job<'a> {
    pub wgsl: &'a str,
    pub uniforms: BTreeMap<(u32, u32), Vec<u8>>,
    pub textures: BTreeMap<(u32, u32), &'a Image>,
    pub vertices: &'a [Vertex],
    pub indices: &'a [u32],
    pub targets: u32,
    pub width: u32,
    pub height: u32,
}

enum Slot {
    Uniform,
    Texture(ImageKind),
    Sampler,
}

/// Every bound global of the module.
fn reflect(wgsl: &str) -> Res<BTreeMap<(u32, u32), Slot>> {
    let module = naga::front::wgsl::parse_str(wgsl).map_err(|e| e.emit_to_string(wgsl))?;
    let mut out = BTreeMap::new();
    for (_, gv) in module.global_variables.iter() {
        let Some(b) = &gv.binding else { continue };
        let slot = match (&gv.space, &module.types[gv.ty].inner) {
            (naga::AddressSpace::Uniform, _) => Slot::Uniform,
            (_, naga::TypeInner::Sampler { .. }) => Slot::Sampler,
            (_, naga::TypeInner::Image { dim, arrayed, .. }) => {
                Slot::Texture(match (dim, arrayed) {
                    (naga::ImageDimension::Cube, _) => ImageKind::Cube,
                    (_, true) => ImageKind::Array,
                    _ => ImageKind::D2,
                })
            }
            _ => return Err(format!("unsupported binding @{} {}", b.group, b.binding).into()),
        };
        out.insert((b.group, b.binding), slot);
    }
    Ok(out)
}

fn white(kind: ImageKind) -> Image {
    let mut i = Image::solid("white", [255; 4], false);
    if kind != ImageKind::D2 {
        i.kind = kind;
        i.layers = if kind == ImageKind::Cube { 6 } else { 1 };
        i.data = [255u8; 4].repeat(i.layers as usize);
    }
    i
}

pub fn run(g: &Gpu, job: &Job<'_>) -> Res<Vec<Target>> {
    let d = &g.device;
    let slots = reflect(job.wgsl)?;
    let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("oracle"),
        source: wgpu::ShaderSource::Wgsl(job.wgsl.into()),
    });
    let smp = sampler(g);
    let groups: Vec<u32> = slots
        .keys()
        .map(|k| k.0)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let max_group = groups.last().copied().map_or(0, |g| g + 1);
    let mut layouts = Vec::new();
    let mut groups_out = Vec::new();
    let mut views = BTreeMap::new();
    let mut buffers = BTreeMap::new();
    for (key, slot) in &slots {
        match slot {
            Slot::Uniform => {
                let bytes = job.uniforms.get(key).ok_or_else(|| {
                    format!("no uniform for @group({}) @binding({})", key.0, key.1)
                })?;
                buffers.insert(
                    *key,
                    d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: bytes,
                        usage: wgpu::BufferUsages::UNIFORM,
                    }),
                );
            }
            Slot::Texture(kind) => {
                let view = match job.textures.get(key) {
                    Some(img) => texture_view(g, img),
                    None => texture_view(g, &white(*kind)),
                };
                views.insert(*key, view);
            }
            Slot::Sampler => {}
        }
    }
    for group in 0..max_group {
        let mut entries = Vec::new();
        let mut binds = Vec::new();
        for (key, slot) in slots.range((group, 0)..(group + 1, 0)) {
            let ty = match slot {
                Slot::Uniform => wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                Slot::Sampler => wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                Slot::Texture(kind) => wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: match kind {
                        ImageKind::D2 => wgpu::TextureViewDimension::D2,
                        ImageKind::Cube => wgpu::TextureViewDimension::Cube,
                        ImageKind::Array => wgpu::TextureViewDimension::D2Array,
                        ImageKind::Volume => wgpu::TextureViewDimension::D3,
                    },
                    multisampled: false,
                },
            };
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: key.1,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty,
                count: None,
            });
            binds.push(wgpu::BindGroupEntry {
                binding: key.1,
                resource: match slot {
                    Slot::Uniform => buffers[key].as_entire_binding(),
                    Slot::Sampler => wgpu::BindingResource::Sampler(&smp),
                    Slot::Texture(_) => wgpu::BindingResource::TextureView(&views[key]),
                },
            });
        }
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &entries,
        });
        groups_out.push(d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &binds,
        }));
        layouts.push(layout);
    }
    let layout_refs: Vec<Option<&wgpu::BindGroupLayout>> = layouts.iter().map(Some).collect();
    let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &layout_refs,
        immediate_size: 0,
    });
    let attrs = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4,
        4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4
    ];
    let format = wgpu::TextureFormat::Rgba32Float;
    let target_states: Vec<Option<wgpu::ColorTargetState>> = (0..job.targets)
        .map(|_| Some(wgpu::ColorTargetState::from(format)))
        .collect();
    let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: Vertex::STRIDE as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attrs,
            })],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &target_states,
        }),
        multiview_mask: None,
        cache: None,
    });
    let vb = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(job.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(job.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let rts: Vec<wgpu::Texture> = (0..job.targets)
        .map(|_| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: job.width,
                    height: job.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        })
        .collect();
    let rt_views: Vec<wgpu::TextureView> = rts
        .iter()
        .map(|t| t.create_view(&Default::default()))
        .collect();
    let attachments: Vec<Option<wgpu::RenderPassColorAttachment<'_>>> = rt_views
        .iter()
        .map(|v| {
            Some(wgpu::RenderPassColorAttachment {
                view: v,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })
        })
        .collect();
    let mut enc = d.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &attachments,
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        for (i, bg) in groups_out.iter().enumerate() {
            pass.set_bind_group(i as u32, bg, &[]);
        }
        pass.set_vertex_buffer(0, vb.slice(..));
        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..job.indices.len() as u32, 0, 0..1);
    }
    g.queue.submit([enc.finish()]);
    rts.iter()
        .map(|t| readback(g, t, job.width, job.height))
        .collect()
}
