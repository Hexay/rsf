//! Render-world half of the pass dump: on a new request, copy the main camera's targets into
//! mappable buffers (HDR colour just before our post pass, depth; on the RRP path also the light
//! accumulation right after our deferred lighting and the G-buffer via `gbuffer_copy`); map them
//! after submission and send the decoded pixels to the main world.

use super::{PassDump, Readback, Target, gbuffer_copy};
use crate::lighting::post::RustPost;
use crate::rrp::{RrpCamera, rrp_lighting};
use bevy::core_pipeline::Core3dSystems;
use bevy::core_pipeline::core_3d::main_opaque_pass_3d;
use bevy::core_pipeline::fullscreen_material::fullscreen_material_system;
use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Buffer, BufferDescriptor, BufferUsages, Extent3d, MapMode, Origin3d, TexelCopyBufferInfo,
    TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect, TextureFormat,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::view::{ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Render, RenderSystems};
use std::sync::atomic::Ordering;

/// What one copied texture becomes: a target, or the packed G-buffer (four targets).
#[derive(Clone, Copy, Debug)]
pub enum Copied {
    One(Target),
    GBuffer,
}

/// Files per request: HDR + depth, plus light accumulation, four G-buffer targets and the class
/// ids on RRP.
pub fn targets_per_dump(rrp: bool) -> usize {
    if rrp { 8 } else { 2 }
}

struct Pending {
    seq: u64,
    total: usize,
    what: Copied,
    format: TextureFormat,
    width: u32,
    height: u32,
    row: u32,
    buffer: Buffer,
}

#[derive(Resource, Default)]
pub struct Copies {
    pending: Vec<Pending>,
}

pub fn add_render_systems(render_app: &mut SubApp, dump: PassDump) {
    gbuffer_copy::init(render_app);
    render_app
        .insert_resource(dump)
        .init_resource::<Copies>()
        .add_systems(
            Core3d,
            (
                copy_targets
                    .in_set(Core3dSystems::PostProcess)
                    .before(fullscreen_material_system::<RustPost>),
                (copy_light_accum, gbuffer_copy::copy_gbuffer)
                    .after(rrp_lighting)
                    .before(main_opaque_pass_3d)
                    .in_set(Core3dSystems::MainPass),
            ),
        )
        .add_systems(Render, map_copies.in_set(RenderSystems::Cleanup));
}

/// The request to serve now, once per system (each keeps its own last-served seq).
pub fn new_request(dump: &PassDump, last: &mut u64) -> Option<u64> {
    let seq = dump.requested.load(Ordering::SeqCst);
    (seq > *last).then(|| {
        *last = seq;
        seq
    })
}

fn bytes_per_texel(f: TextureFormat) -> Option<u32> {
    match f {
        TextureFormat::Rgba16Float => Some(8),
        TextureFormat::Rgba32Float | TextureFormat::Rgba32Uint => Some(16),
        TextureFormat::Depth32Float => Some(4),
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => Some(4),
        _ => None,
    }
}

/// Queues a texture -> buffer copy of `tex` for request `seq`.
pub fn push_copy(
    ctx: &mut RenderContext,
    copies: &mut Copies,
    (seq, total, what): (u64, usize, Copied),
    tex: &Texture,
    aspect: TextureAspect,
) {
    let Some(texel) = bytes_per_texel(tex.format()).filter(|_| tex.sample_count() == 1) else {
        warn!("fidelity: {what:?} target {:?} x{} not dumpable", tex.format(), tex.sample_count());
        return;
    };
    let (width, height) = (tex.width(), tex.height());
    let row = RenderDevice::align_copy_bytes_per_row((width * texel) as usize) as u32;
    let buffer = ctx.render_device().create_buffer(&BufferDescriptor {
        label: Some("fidelity pass dump"),
        size: (row * height) as u64,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    ctx.command_encoder().copy_texture_to_buffer(
        TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect,
        },
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    copies.pending.push(Pending {
        seq,
        total,
        what,
        format: tex.format(),
        width,
        height,
        row,
        buffer,
    });
}

type PostView = (&'static ViewTarget, Option<&'static ViewDepthStencilTexture>, Has<RrpCamera>);

fn copy_targets(
    view: ViewQuery<PostView, With<RustPost>>,
    dump: Res<PassDump>,
    mut copies: ResMut<Copies>,
    mut last: Local<u64>,
    mut ctx: RenderContext,
) {
    let Some(seq) = new_request(&dump, &mut last) else {
        return;
    };
    let (target, depth, rrp) = view.into_inner();
    let total = targets_per_dump(rrp);
    let hdr = (seq, total, Copied::One(Target::HdrPrePost));
    push_copy(&mut ctx, &mut copies, hdr, target.main_texture(), TextureAspect::All);
    if let Some(d) = depth {
        let job = (seq, total, Copied::One(Target::Depth));
        push_copy(&mut ctx, &mut copies, job, d.texture(), TextureAspect::DepthOnly);
    }
}

fn copy_light_accum(
    view: ViewQuery<&ViewTarget, With<RrpCamera>>,
    dump: Res<PassDump>,
    mut copies: ResMut<Copies>,
    mut last: Local<u64>,
    mut ctx: RenderContext,
) {
    let Some(seq) = new_request(&dump, &mut last) else {
        return;
    };
    let job = (seq, targets_per_dump(true), Copied::One(Target::LightAccum));
    push_copy(&mut ctx, &mut copies, job, view.into_inner().main_texture(), TextureAspect::All);
}

fn texel_words(format: TextureFormat, texel: &[u8]) -> [f32; 4] {
    let f32_at =
        |i: usize| f32::from_le_bytes([texel[i], texel[i + 1], texel[i + 2], texel[i + 3]]);
    let f16_at = |i: usize| half::f16::from_le_bytes([texel[i], texel[i + 1]]).to_f32();
    match format {
        TextureFormat::Rgba16Float => [f16_at(0), f16_at(2), f16_at(4), f16_at(6)],
        TextureFormat::Rgba32Float => [f32_at(0), f32_at(4), f32_at(8), f32_at(12)],
        TextureFormat::Depth32Float => {
            let d = f32_at(0);
            [d, d, d, 1.0]
        }
        TextureFormat::Rgba32Uint => {
            let r = u32::from_le_bytes([texel[0], texel[1], texel[2], texel[3]]) as f32;
            [r, r, r, 1.0]
        }
        _ => [0, 1, 2, 3].map(|i| f32::from(texel[i]) / 255.0),
    }
}

/// Pixels of one mapped copy, as one or four readbacks.
fn decode(p: &Pending, data: &[u8]) -> Vec<(Target, Vec<[f32; 4]>)> {
    let texel = bytes_per_texel(p.format).unwrap_or(4) as usize;
    let texels = (0..p.height as usize).flat_map(|y| {
        data[y * p.row as usize..][..p.width as usize * texel].chunks_exact(texel)
    });
    match p.what {
        Copied::One(t) => vec![(t, texels.map(|t| texel_words(p.format, t)).collect())],
        Copied::GBuffer => {
            let mut out: [Vec<[f32; 4]>; 4] = Default::default();
            for t in texels {
                let w = [0, 4, 8, 12].map(|i| u32::from_le_bytes([t[i], t[i + 1], t[i + 2], t[i + 3]]));
                for (o, v) in out.iter_mut().zip(crate::rrp::gbuffer::decode(w)) {
                    o.push(v);
                }
            }
            Target::GBUFFER.into_iter().zip(out).collect()
        }
    }
}

/// Runs after the frame's commands were submitted (Cleanup), as Bevy's own GPU readback does.
fn map_copies(mut copies: ResMut<Copies>, dump: Res<PassDump>) {
    for p in copies.pending.drain(..) {
        let tx = dump.tx.clone();
        let buffer = p.buffer.clone();
        buffer.slice(..).map_async(MapMode::Read, move |res| {
            if let Err(e) = res {
                warn!("fidelity: pass dump map failed: {e}");
                return;
            }
            let decoded = match p.buffer.slice(..).get_mapped_range() {
                Ok(data) => decode(&p, &data),
                Err(_) => Vec::new(),
            };
            p.buffer.unmap();
            for (target, px) in decoded {
                let _ = tx.send(Readback {
                    seq: p.seq,
                    total: p.total,
                    target,
                    width: p.width,
                    height: p.height,
                    px,
                });
            }
        });
    }
}
