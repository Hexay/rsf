//! The translated G-buffer pass on the render graph: after bevy's deferred prepass, a view's
//! visible translated draws into vanilla's four targets over the view's depth, then the pack pass
//! into the view's G-buffer. docs/client/MATERIALS-XLATE.md § Drawing.

use super::XlateDraw;
use super::cache::{Cache, Gpu, Item, Verdict};
use super::defaults::Defaults;
use super::globals::{Frame, ViewConstants};
use super::pack::{Intermediate, Packer};
use crate::rrp::{ProbeCamera, RrpCamera, RrpInputs};
use bevy::camera::visibility::VisibleEntities;
use bevy::core_pipeline::deferred::node::late_deferred_prepass;
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::StoreOp;
use bevy::render::renderer::{RenderAdapterInfo, RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::sync_world::MainEntity;
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use crossbeam_channel::Sender;
use rsf_shader_xlate::gpu::{Caps, wgpu};
use std::any::TypeId;
use std::collections::HashMap;

/// Frames between sweeps of unused view- and draw-scoped objects.
const SWEEP_EVERY: u64 = 512;

#[derive(Resource)]
struct Extracted {
    items: Vec<Item>,
    /// Per camera (main-world entity): the items its own visibility pass kept.
    visible: HashMap<Entity, Vec<usize>>,
    frame: Frame,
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
        .insert_resource(Extracted {
            items: Vec::new(),
            visible: HashMap::new(),
            frame: Frame::DARK,
        })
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

fn frame(seconds: f32, inputs: Option<&RrpInputs>) -> Frame {
    let Some(p) = inputs.map(|i| &i.params) else {
        return Frame { seconds, ..Frame::DARK };
    };
    Frame {
        seconds,
        sh: p.sh,
        light_dir: Vec3::new(p.sun_dir.x, p.sun_dir.y, -p.sun_dir.z),
    }
}

type Draws = (&'static GlobalTransform, &'static Mesh3d, &'static XlateDraw);

/// Each camera's translated draws, from the list Bevy's visibility pass made for it (frustum and
/// render layers): a draw only the sun's cascades or another camera see is not drawn here.
fn extract(
    mut out: ResMut<Extracted>,
    mut cache: ResMut<Cache>,
    draws: Extract<Query<Draws>>,
    cameras: Extract<Query<(Entity, &VisibleEntities), With<Camera3d>>>,
    time: Extract<Res<Time>>,
    inputs: Extract<Option<Res<RrpInputs>>>,
) {
    cache.frame += 1;
    let out = &mut *out;
    out.frame = frame(time.elapsed_secs(), inputs.as_deref());
    out.items.clear();
    out.visible.clear();
    let mut index: HashMap<Entity, usize> = HashMap::new();
    for (camera, seen) in &cameras {
        let mut list = Vec::new();
        for &entity in seen.get(TypeId::of::<Mesh3d>()) {
            let Ok((transform, mesh, draw)) = draws.get(entity) else {
                continue;
            };
            let at = *index.entry(entity).or_insert_with(|| {
                out.items.push(Item {
                    entity,
                    world: transform.to_matrix(),
                    mesh: mesh.id(),
                    source: draw.0.clone(),
                });
                out.items.len() - 1
            });
            list.push(at);
        }
        if !list.is_empty() {
            out.visible.insert(camera, list);
        }
    }
}

fn report(mut cache: ResMut<Cache>, verdicts: Res<Verdicts>) {
    for v in cache.verdicts.drain(..) {
        _ = verdicts.0.send(v);
    }
    if cache.frame.is_multiple_of(SWEEP_EVERY) {
        cache.sweep();
    }
}

type Views = (
    Entity,
    &'static MainEntity,
    &'static ExtractedView,
    &'static ViewPrepassTextures,
    &'static ViewDepthStencilTexture,
    Has<ProbeCamera>,
);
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
    let (view_entity, main, view, prepass, depth, probe) = view.into_inner();
    let (Some(mut shared), Some(deferred)) = (shared, &prepass.deferred) else {
        return;
    };
    let Some(visible) = extracted.visible.get(&main.id()) else {
        return;
    };
    let extent = deferred.texture.texture.size();
    let size = (extent.width, extent.height);
    let world_from_view = view.world_from_view.to_matrix();
    let clip_from_world = view.clip_from_world.unwrap_or_else(|| view.clip_from_view * world_from_view.inverse());
    let far = if probe { crate::probe::FAR } else { crate::view::VANILLA_FAR };
    let constants = ViewConstants::new(clip_from_world, world_from_view, view.clip_from_view, size, far, extracted.frame);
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
    for item in visible.iter().filter_map(|&i| extracted.items.get(i)) {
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
