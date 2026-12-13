//! The translated side of `xlate-sweep`: the pass variant's `rsf_shader_xlate` modules drawing
//! the scene quad on wgpu, once into float targets (compared raw) and once into vanilla's
//! formats, packed by rsf-game's conversion pass and decoded as rsf-game decodes its G-buffer.

use super::pack::{self, Intermediate, Packer};
use super::packed;
use crate::assets::Res;
use crate::ours::gpu::{readback, texture_view};
use crate::scene::{Image, Target, Vertex};
use crate::xlate_post::translated::Gpu;
use rsf_shader_xlate::Pass;
use rsf_shader_xlate::fill::Globals;
use rsf_shader_xlate::gpu::{Inputs, PassPipeline, Raster, Route, SamplerSpec, VertexFeed};
use rsf_shader_xlate::interface::Semantic;
use wgpu::util::DeviceExt;

pub struct Drawn {
    /// WGSL or SPIR-V passthrough, per stage.
    pub routes: [Route; 2],
    /// The pass's float outputs, one per target the reference captured.
    pub raw: Vec<Target>,
    /// RT0..RT3 decoded from the packed G-buffer.
    pub packed: [Target; 4],
}

/// The reference side's sampler: point, repeat (only the top mip is uploaded).
const POINT_REPEAT: SamplerSpec = SamplerSpec {
    filter: 0,
    wrap: [0; 3],
    compare: false,
};

/// Where `scene::Vertex` holds a semantic, as `d3d::draw::element` lays the reference out.
fn element(s: &Semantic) -> Option<(u64, wgpu::VertexFormat)> {
    use wgpu::VertexFormat as F;
    let (offset, format) = match (s.name.as_str(), s.index) {
        ("POSITION", 0) => (Vertex::POS, F::Float32x3),
        ("NORMAL", 0) => (Vertex::NORMAL, F::Float32x3),
        ("TANGENT", 0) => (Vertex::TANGENT, F::Float32x4),
        ("TEXCOORD", i @ 0..=3) => (Vertex::UV + 16 * i, F::Float32x4),
        ("COLOR", 0) => (Vertex::COLOR, F::Float32x4),
        _ => return None,
    };
    Some((u64::from(offset), format))
}

fn target(g: &Gpu, format: wgpu::TextureFormat, (width, height): (u32, u32)) -> wgpu::Texture {
    g.gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("xlate-sweep target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

fn draw(
    g: &Gpu,
    pipeline: &PassPipeline,
    inputs: &Inputs<'_>,
    mesh: &Mesh,
    attachments: &[Option<wgpu::RenderPassColorAttachment<'_>>],
) -> Res<wgpu::CommandEncoder> {
    let groups = pipeline.bind_groups(&g.gpu.device, inputs)?;
    let mut enc = g.gpu.device.create_command_encoder(&Default::default());
    {
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("xlate-sweep"),
            color_attachments: attachments,
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(pipeline.pipeline());
        rp.set_bind_group(0, &groups[0], &[]);
        rp.set_bind_group(1, &groups[1], &[]);
        rp.set_vertex_buffer(0, mesh.vertices.slice(..));
        if let Some(defaults) = pipeline.vertex_defaults() {
            rp.set_vertex_buffer(1, defaults.slice(..));
        }
        rp.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        rp.draw_indexed(0..mesh.count, 0, 0..1);
    }
    Ok(enc)
}

fn decode(t: &Target) -> [Target; 4] {
    let mut out = [0, 1, 2, 3].map(|_| Target {
        width: t.width,
        height: t.height,
        pixels: Vec::with_capacity(t.pixels.len()),
    });
    for p in &t.pixels {
        let rts = packed::decode(p.map(f32::to_bits));
        for (o, rt) in out.iter_mut().zip(rts) {
            o.pixels.push(rt);
        }
    }
    out
}

/// `images`: every texture slot's image by property name; `raw_targets`: how many float targets
/// the reference captured.
pub fn run(
    (g, packer): (&Gpu, &Packer),
    pass: &Pass,
    globals: Globals<'_>,
    images: &[(String, Image)],
    scene: (&[Vertex], &[u32]),
    size: (u32, u32),
    raw_targets: usize,
) -> Res<Drawn> {
    let device = &g.gpu.device;
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let views: Vec<(&str, wgpu::TextureView)> = images.iter().map(|(n, img)| (n.as_str(), texture_view(&g.gpu, img))).collect();
    let white = texture_view(&g.gpu, &Image::solid("white", [255; 4], false));
    let texture = |name: &str| views.iter().find(|(n, _)| *n == name).map(|(_, v)| (v, POINT_REPEAT));
    let inputs = Inputs {
        globals,
        texture: &texture,
        white: &white,
        sampler: Some(POINT_REPEAT),
    };
    let raster = || Raster {
        vertex: Some(VertexFeed {
            stride: u64::from(Vertex::STRIDE),
            element: &element,
        }),
        ..Default::default()
    };
    let mesh = Mesh {
        vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(scene.0),
            usage: wgpu::BufferUsages::VERTEX,
        }),
        indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(scene.1),
            usage: wgpu::BufferUsages::INDEX,
        }),
        count: scene.1.len() as u32,
    };

    let float = vec![wgpu::TextureFormat::Rgba32Float; raw_targets];
    let raw_pipeline = PassPipeline::with_raster(device, pass.clone(), &float, &raster(), &g.caps, false, "xlate-sweep raw")?;
    let raw_textures: Vec<wgpu::Texture> = float.iter().map(|f| target(g, *f, size)).collect();
    let raw_views: Vec<wgpu::TextureView> = raw_textures.iter().map(|t| t.create_view(&Default::default())).collect();
    let attachments: Vec<_> = raw_views
        .iter()
        .map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })
        })
        .collect();
    let enc = draw(g, &raw_pipeline, &inputs, &mesh, &attachments)?;
    g.gpu.queue.submit([enc.finish()]);

    let vanilla = PassPipeline::with_raster(device, pass.clone(), &pack::TARGETS, &raster(), &g.caps, false, "xlate-sweep gbuffer")?;
    let intermediate = Intermediate::new(device, size);
    let packed_texture = target(g, pack::PACKED, size);
    let mut enc = draw(g, &vanilla, &inputs, &mesh, &intermediate.attachments())?;
    packer.pack(device, &mut enc, &intermediate, &packed_texture.create_view(&Default::default()));
    g.gpu.queue.submit([enc.finish()]);

    if let Some(e) = pollster::block_on(scope.pop()) {
        let text = e.to_string();
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "Caused by:").collect();
        return Err(lines.into_iter().skip(1).take(4).collect::<Vec<_>>().join(" / ").into());
    }
    let raw = raw_textures.iter().map(|t| readback(&g.gpu, t, size.0, size.1)).collect::<Res<Vec<_>>>()?;
    Ok(Drawn {
        routes: raw_pipeline.routes,
        raw,
        packed: decode(&readback(&g.gpu, &packed_texture, size.0, size.1)?),
    })
}
