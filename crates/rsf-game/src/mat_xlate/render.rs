//! The translated G-buffer pass on the render graph: after bevy's deferred prepass, every
//! visible translated draw into vanilla's four targets over the view's depth, then the pack pass
//! into the view's G-buffer. docs/client/MATERIALS-XLATE.md § Drawing.

use super::XlateDraw;
use super::cache::{Cache, Gpu, Item, Verdict};
use super::defaults::Defaults;
use super::globals::ViewConstants;
use super::pack::{Intermediate, Packer};
use crate::rrp::{ProbeCamera, RrpCamera};
use bevy::core_pipeline::deferred::node::late_deferred_prepass;
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::StoreOp;
use bevy::render::renderer::{RenderAdapterInfo, RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use crossbeam_channel::Sender;
use rsf_shader_xlate::gpu::{Caps, wgpu};
use std::collections::HashMap;

/// Frames between sweeps of unused view- and draw-scoped objects.
const SWEEP_EVERY: u64 = 512;

#[derive(Resource, Default)]
struct Extracted {
    items: Vec<Item>,
    seconds: f32,
}

#[derive(Resource)]
struct Shared {
    packer: Packer,
    defaults: Defaults,
    targets: HashMap<(u32, u32), Intermediate>,
}

/// DX12 would compile with FXC (`Caps::dx12_fxc`).
#[derive(Resource, Clone, Copy)]
struct Dx12Fxc(bool);

#[derive(Resource)]
struct Verdicts(Sender<Verdict>);

pub fn add_render_systems(app: &mut App, fxc: bool, verdicts: Sender<Verdict>) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .insert_resource(Dx12Fxc(fxc))
        .insert_resource(Verdicts(verdicts))
        .init_resource::<Extracted>()
        .init_resource::<Cache>()
        .add_systems(RenderStartup, init_shared)
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, report.in_set(RenderSystems::Cleanup))
        .add_systems(
            Core3d,
            draw_translated
                .after(late_deferred_prepass)
                .in_set(Core3dSystems::Prepass),
        );
}

fn init_shared(mut commands: Commands, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    commands.insert_resource(Shared {
        packer: Packer::new(device.wgpu_device()),
        defaults: Defaults::new(device.wgpu_device(), &queue),
        targets: HashMap::new(),
    });
}

type Draws = (Entity, &'static GlobalTransform, &'static Mesh3d, &'static XlateDraw, &'static ViewVisibility);

fn extract(
    mut out: ResMut<Extracted>,
    mut cache: ResMut<Cache>,
    draws: Extract<Query<Draws>>,
    time: Extract<Res<Time>>,
) {
    cache.frame += 1;
    out.seconds = time.elapsed_secs();
    out.items.clear();
    let visible = draws.iter().filter(|d| d.4.get());
    out.items.extend(visible.map(|(entity, transform, mesh, draw, _)| Item {
        entity,
        world: transform.to_matrix(),
        mesh: mesh.id(),
        source: draw.0.clone(),
    }));
}

fn report(mut cache: ResMut<Cache>, verdicts: Res<Verdicts>) {
    for v in cache.verdicts.drain(..) {
        _ = verdicts.0.send(v);
    }
    if cache.frame.is_multiple_of(SWEEP_EVERY) {
        cache.sweep();
    }
}

type Views = (Entity, &'static ExtractedView, &'static ViewPrepassTextures, &'static ViewDepthStencilTexture);
type DeferredViews = Or<(With<RrpCamera>, With<ProbeCamera>)>;
type Assets3<'w> = (Res<'w, RenderAssets<RenderMesh>>, Res<'w, MeshAllocator>, Res<'w, RenderAssets<GpuImage>>);
type Device3<'w> = (Res<'w, RenderDevice>, Res<'w, RenderQueue>, Res<'w, RenderAdapterInfo>, Res<'w, Dx12Fxc>);

fn draw_translated(
    view: ViewQuery<Views, DeferredViews>,
    extracted: Res<Extracted>,
    shared: Option<ResMut<Shared>>,
    mut cache: ResMut<Cache>,
    (meshes, allocator, images): Assets3,
    (device, queue, adapter, fxc): Device3,
    mut ctx: RenderContext,
) {
    let (view_entity, view, prepass, depth) = view.into_inner();
    let (Some(mut shared), Some(deferred)) = (shared, &prepass.deferred) else {
        return;
    };
    if extracted.items.is_empty() {
        return;
    }
    let extent = deferred.texture.texture.size();
    let size = (extent.width, extent.height);
    let world_from_view = view.world_from_view.to_matrix();
    let clip_from_world = view.clip_from_world.unwrap_or_else(|| view.clip_from_view * world_from_view.inverse());
    let constants = ViewConstants::new(clip_from_world, world_from_view, view.clip_from_view, size, extracted.seconds);
    let Shared { packer, defaults, targets } = &mut *shared;
    let gpu = Gpu {
        device: device.wgpu_device(),
        queue: &queue,
        caps: Caps {
            backend: adapter.backend,
            passthrough: adapter.backend == wgpu::Backend::Vulkan
                && device.features().contains(wgpu::Features::PASSTHROUGH_SHADERS),
            dx12_fxc: fxc.0,
        },
        images: &images,
        defaults,
        depth_format: depth.texture().format(),
    };
    let mut ready = Vec::new();
    for item in &extracted.items {
        let (Some(mesh), Some(vertices)) = (meshes.get(item.mesh), allocator.mesh_vertex_slice(&item.mesh)) else {
            continue;
        };
        if let Some(r) = cache.ready(&gpu, (view_entity, &constants), item, mesh) {
            ready.push((r, mesh, vertices, allocator.mesh_index_slice(&item.mesh)));
        }
    }
    if ready.is_empty() {
        return;
    }
    let targets = targets.entry(size).or_insert_with(|| Intermediate::new(gpu.device, size));
    let encoder = ctx.command_encoder();
    {
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("mat_xlate gbuffer"),
            color_attachments: &targets.attachments(),
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        for (r, mesh, vertices, indices) in &ready {
            let vertex_buffer: &wgpu::Buffer = vertices.buffer;
            rp.set_pipeline(r.pipeline.pipeline());
            rp.set_bind_group(0, &r.groups[0], &[]);
            rp.set_bind_group(1, &r.groups[1], &[]);
            rp.set_vertex_buffer(0, vertex_buffer.slice(..));
            if let Some(constant) = r.pipeline.vertex_defaults() {
                rp.set_vertex_buffer(1, constant.slice(..));
            }
            match (&mesh.buffer_info, indices) {
                (RenderMeshBufferInfo::Indexed { count, index_format }, Some(indices)) => {
                    let index_buffer: &wgpu::Buffer = indices.buffer;
                    rp.set_index_buffer(index_buffer.slice(..), *index_format);
                    let first = indices.range.start;
                    rp.draw_indexed(first..first + count, vertices.range.start as i32, 0..1); // as-ok: base vertex
                }
                (RenderMeshBufferInfo::NonIndexed, _) => rp.draw(vertices.range.clone(), 0..1),
                (RenderMeshBufferInfo::Indexed { .. }, None) => {}
            }
        }
    }
    packer.pack(gpu.device, encoder, targets, &deferred.texture.default_view);
}
