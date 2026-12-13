//! The translated side of `xlate-sweep` and `xlate-mesh`: the pass variant's `rsf_shader_xlate`
//! modules drawing a vertex buffer on wgpu, once into float targets (compared raw) and once into
//! vanilla's formats, packed by rsf-game's conversion pass and decoded as rsf-game decodes its
//! G-buffer.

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
    /// RT0..RT3 decoded from the packed G-buffer; None when run without a packer.
    pub packed: Option<[Target; 4]>,
}

/// The reference side's sampler: point, repeat (only the top mip is uploaded).
const POINT_REPEAT: SamplerSpec = SamplerSpec {
    filter: 0,
    wrap: [0; 3],
    compare: false,
};
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

pub type Element<'a> = &'a dyn Fn(&Semantic) -> Option<(u64, wgpu::VertexFormat)>;

/// What is drawn: one vertex buffer, where the stage's inputs sit in it, and its triangles.
pub struct MeshIn<'a> {
    pub vertices: &'a [u8],
    pub stride: u64,
    pub element: Element<'a>,
    pub indices: &'a [u32],
    /// A mesh: culled so, and depth-tested (reversed Z). None: the scene quad, neither.
    pub winding: Option<(Option<wgpu::Face>, wgpu::FrontFace)>,
}

/// Where `scene::Vertex` holds a semantic, as `d3d::draw::element` lays the reference out.
fn quad_element(s: &Semantic) -> Option<(u64, wgpu::VertexFormat)> {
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

impl<'a> MeshIn<'a> {
    pub fn quad(vertices: &'a [Vertex], indices: &'a [u32]) -> Self {
        Self {
            vertices: bytemuck::cast_slice(vertices),
            stride: u64::from(Vertex::STRIDE),
            element: &quad_element,
            indices,
            winding: None,
        }
    }

    fn raster(&self) -> Raster<'_> {
        // Gotcha: the scene quad faces its camera clockwise here; SV_IsFrontFace readers flip their normal otherwise.
        let (cull, front_face) = self.winding.unwrap_or((None, wgpu::FrontFace::Cw));
        Raster {
            vertex: Some(VertexFeed {
                stride: self.stride,
                element: self.element,
            }),
            depth: self.winding.map(|_| wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            cull,
            front_face,
            blend: None,
        }
    }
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

struct Buffers {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    /// Cleared before each draw of a depth-tested mesh.
    depth: Option<wgpu::TextureView>,
}

fn draw(
    g: &Gpu,
    pipeline: &PassPipeline,
    inputs: &Inputs<'_>,
    mesh: &Buffers,
    attachments: &[Option<wgpu::RenderPassColorAttachment<'_>>],
) -> Res<wgpu::CommandEncoder> {
    let groups = pipeline.bind_groups(&g.gpu.device, inputs)?;
    let mut enc = g.gpu.device.create_command_encoder(&Default::default());
    {
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("xlate-sweep"),
            color_attachments: attachments,
            depth_stencil_attachment: mesh.depth.as_ref().map(|view| wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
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
/// the reference captured. Without a packer (a forward pass) only those are drawn.
pub fn run(
    (g, packer): (&Gpu, Option<&Packer>),
    pass: &Pass,
    globals: Globals<'_>,
    images: &[(String, Image)],
    scene: &MeshIn<'_>,
    size: (u32, u32),
    raw_targets: usize,
) -> Res<Drawn> {
    let device = &g.gpu.device;
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let views: Vec<(&str, wgpu::TextureView)> = images.iter().map(|(n, img)| (n.as_str(), texture_view(&g.gpu, img))).collect();
    let white = texture_view(&g.gpu, &Image::solid("white", [255; 4], false));
    // see d3d::resources::sampler
    let sampler = SamplerSpec {
        filter: u8::from(scene.winding.is_some()),
        ..POINT_REPEAT
    };
    let texture = |name: &str| views.iter().find(|(n, _)| *n == name).map(|(_, v)| (v, sampler));
    let inputs = Inputs {
        globals,
        texture: &texture,
        white: &white,
        sampler: Some(sampler),
    };
    let mesh = Buffers {
        vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: scene.vertices,
            usage: wgpu::BufferUsages::VERTEX,
        }),
        indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(scene.indices),
            usage: wgpu::BufferUsages::INDEX,
        }),
        count: scene.indices.len() as u32,
        depth: scene.winding.map(|_| target(g, DEPTH, size).create_view(&Default::default())),
    };

    let float = vec![wgpu::TextureFormat::Rgba32Float; raw_targets];
    let raw_pipeline = PassPipeline::with_raster(device, pass.clone(), &float, &scene.raster(), &g.caps, false, "xlate-sweep raw")?;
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

    let mut packed_texture = None;
    if let Some(packer) = packer {
        let vanilla = PassPipeline::with_raster(device, pass.clone(), &pack::TARGETS, &scene.raster(), &g.caps, false, "xlate-sweep gbuffer")?;
        let intermediate = Intermediate::new(device, size);
        let texture = target(g, pack::PACKED, size);
        let mut enc = draw(g, &vanilla, &inputs, &mesh, &intermediate.attachments())?;
        packer.pack(device, &mut enc, &intermediate, &texture.create_view(&Default::default()));
        g.gpu.queue.submit([enc.finish()]);
        packed_texture = Some(texture);
    }

    if let Some(e) = pollster::block_on(scope.pop()) {
        let text = e.to_string();
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "Caused by:").collect();
        return Err(lines.into_iter().skip(1).take(4).collect::<Vec<_>>().join(" / ").into());
    }
    let raw = raw_textures.iter().map(|t| readback(&g.gpu, t, size.0, size.1)).collect::<Res<Vec<_>>>()?;
    let packed = match &packed_texture {
        Some(t) => Some(decode(&readback(&g.gpu, t, size.0, size.1)?)),
        None => None,
    };
    Ok(Drawn {
        routes: raw_pipeline.routes,
        raw,
        packed,
    })
}
