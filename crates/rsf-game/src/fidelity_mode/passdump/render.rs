//! Render-world half of the pass dump: on a new request, copy the main camera's HDR colour (just
//! before our post pass) and depth into mappable buffers; map them after submission and send the
//! decoded pixels to the main world.

use super::{PassDump, Readback, Target};
use crate::lighting::post::RustPost;
use bevy::core_pipeline::Core3dSystems;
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

struct Pending {
    seq: u64,
    total: usize,
    target: Target,
    format: TextureFormat,
    width: u32,
    height: u32,
    row: u32,
    buffer: Buffer,
}

#[derive(Resource, Default)]
struct Copies {
    last_seq: u64,
    pending: Vec<Pending>,
}

pub fn add_render_systems(render_app: &mut SubApp, dump: PassDump) {
    render_app
        .insert_resource(dump)
        .init_resource::<Copies>()
        .add_systems(
            Core3d,
            copy_targets
                .in_set(Core3dSystems::PostProcess)
                .before(fullscreen_material_system::<RustPost>),
        )
        .add_systems(Render, map_copies.in_set(RenderSystems::Cleanup));
}

fn bytes_per_texel(f: TextureFormat) -> Option<u32> {
    match f {
        TextureFormat::Rgba16Float => Some(8),
        TextureFormat::Rgba32Float => Some(16),
        TextureFormat::Depth32Float => Some(4),
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => Some(4),
        _ => None,
    }
}

fn copy_targets(
    view: ViewQuery<(&ViewTarget, Option<&ViewDepthStencilTexture>), With<RustPost>>,
    dump: Res<PassDump>,
    mut copies: ResMut<Copies>,
    mut ctx: RenderContext,
) {
    let seq = dump.requested.load(Ordering::SeqCst);
    if seq <= copies.last_seq {
        return;
    }
    copies.last_seq = seq;
    let (target, depth) = view.into_inner();
    let mut jobs: Vec<(Target, &Texture, TextureAspect)> = vec![(
        Target::HdrPrePost,
        target.main_texture(),
        TextureAspect::All,
    )];
    if let Some(d) = depth {
        jobs.push((
            Target::Depth,
            &d.attachment.texture.texture,
            TextureAspect::DepthOnly,
        ));
    }
    jobs.retain(|(t, tex, _)| {
        let ok = tex.sample_count() == 1 && bytes_per_texel(tex.format()).is_some();
        if !ok {
            warn!(
                "fidelity: {t:?} target {:?} x{} not dumpable",
                tex.format(),
                tex.sample_count()
            );
        }
        ok
    });
    let total = jobs.len();
    for (t, tex, aspect) in jobs {
        let (width, height) = (tex.width(), tex.height());
        let Some(texel) = bytes_per_texel(tex.format()) else {
            continue;
        };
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
            target: t,
            format: tex.format(),
            width,
            height,
            row,
            buffer,
        });
    }
}

fn decode(format: TextureFormat, texel: &[u8]) -> [f32; 4] {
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
        _ => [0, 1, 2, 3].map(|i| f32::from(texel[i]) / 255.0),
    }
}

/// Runs after the frame's commands were submitted (Cleanup), as Bevy's own GPU readback does.
fn map_copies(mut copies: ResMut<Copies>, dump: Res<PassDump>) {
    for p in copies.pending.drain(..) {
        let tx = dump.tx.clone();
        let Pending {
            seq,
            total,
            target,
            format,
            width,
            height,
            row,
            buffer,
        } = p;
        let mapped = buffer.clone();
        buffer.slice(..).map_async(MapMode::Read, move |res| {
            if let Err(e) = res {
                warn!("fidelity: pass dump map failed: {e}");
                return;
            }
            let texel = bytes_per_texel(format).unwrap_or(4) as usize;
            let mut px = Vec::with_capacity((width * height) as usize);
            if let Ok(data) = mapped.slice(..).get_mapped_range() {
                for y in 0..height as usize {
                    let line = &data[y * row as usize..][..width as usize * texel];
                    px.extend(line.chunks_exact(texel).map(|t| decode(format, t)));
                }
            }
            mapped.unmap();
            let _ = tx.send(Readback {
                seq,
                total,
                target,
                width,
                height,
                px,
            });
        });
    }
}
