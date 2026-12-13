//! The translated passes on the render graph. G-buffer: after bevy's deferred prepass, a view's
//! visible translated draws into vanilla's four targets over the view's depth, then the pack
//! pass into the view's G-buffer. Forward: after bevy's transparent pass, the view's forward
//! draws into its colour target, by queue and then back to front.
//! docs/client/MATERIALS-XLATE.md § Drawing, § Forward.

use super::cache::{Cache, Item, Verdict};
use super::defaults::Defaults;
use super::draws::{Device, Dx12Fxc, Geometry, view_constants};
use super::extract::{self, Extracted};
use super::pack::{Intermediate, Packer};
use super::skin::Skins;
use crate::rrp::{ProbeCamera, RrpCamera};
use bevy::core_pipeline::core_3d::main_transparent_pass_3d;
use bevy::core_pipeline::deferred::node::late_deferred_prepass;
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::render_resource::StoreOp;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::sync_world::MainEntity;
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use crossbeam_channel::Sender;
use rsf_shader_xlate::gpu::wgpu;
use std::cmp::Ordering;
use std::collections::HashMap;

/// Frames between sweeps of unused view- and draw-scoped objects.
const SWEEP_EVERY: u64 = 512;

#[derive(Resource)]
pub struct Shared {
    packer: Packer,
    pub defaults: Defaults,
    targets: HashMap<(u32, u32), Intermediate>,
}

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
        .init_resource::<Skins>()
        .add_systems(RenderStartup, init_shared)
        .add_systems(ExtractSchedule, extract::extract)
        .add_systems(Render, extract::skin_draws.in_set(RenderSystems::PrepareResources))
        .add_systems(Render, report.in_set(RenderSystems::Cleanup))
        .add_systems(
            Core3d,
            (
                draw_translated.after(late_deferred_prepass).in_set(Core3dSystems::Prepass),
                draw_forward.after(main_transparent_pass_3d).in_set(Core3dSystems::MainPass),
            ),
        );
}

fn init_shared(mut commands: Commands, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    commands.insert_resource(Shared {
        packer: Packer::new(device.wgpu_device()),
        defaults: Defaults::new(device.wgpu_device(), &queue),
        targets: HashMap::new(),
    });
}

fn report(mut cache: ResMut<Cache>, mut skins: ResMut<Skins>, verdicts: Res<Verdicts>) {
    for v in cache.verdicts.drain(..) {
        _ = verdicts.0.send(v);
    }
    if cache.frame.is_multiple_of(SWEEP_EVERY) {
        cache.sweep();
        skins.sweep(cache.frame.saturating_sub(SWEEP_EVERY));
    }
}

type Views = (
    Entity,
    &'static MainEntity,
    &'static ExtractedView,
    &'static ViewPrepassTextures,
    &'static ViewDepthStencilTexture,
    &'static ViewTarget,
    Has<ProbeCamera>,
);
type DeferredViews = Or<(With<RrpCamera>, With<ProbeCamera>)>;

fn draw_translated(
    view: ViewQuery<Views, DeferredViews>,
    extracted: Res<Extracted>,
    shared: Option<ResMut<Shared>>,
    mut cache: ResMut<Cache>,
    geometry: Geometry,
    device: Device,
    mut ctx: RenderContext,
) {
    let (view_entity, main, view, prepass, depth, target, probe) = view.into_inner();
    let (Some(mut shared), Some(deferred)) = (shared, &prepass.deferred) else {
        return;
    };
    let Some(visible) = extracted.visible.get(&main.id()) else {
        return;
    };
    let extent = deferred.texture.texture.size();
    let size = (extent.width, extent.height);
    let far = if probe { crate::probe::FAR } else { crate::view::VANILLA_FAR };
    let constants = view_constants(view, size, far, &extracted);
    let Shared { packer, defaults, targets } = &mut *shared;
    let gpu = device.gpu(defaults, (depth.texture().format(), target.main_texture_format()));
    let items = visible.iter().filter_map(|&i| extracted.items.get(i)).filter(|i| i.source.forward.is_none());
    let ready: Vec<_> = items.filter_map(|item| geometry.drawable(&mut cache, &gpu, (view_entity, &constants), item)).collect();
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
        ready.iter().for_each(|d| d.draw(&mut rp));
    }
    packer.pack(gpu.device, encoder, targets, &deferred.texture.default_view);
}

/// Unity's order: by queue, and past the opaque queues the farthest first.
fn forward_order(a: &Item, b: &Item, eye: Vec3) -> Ordering {
    let (Some(fa), Some(fb)) = (&a.source.forward, &b.source.forward) else {
        return Ordering::Equal;
    };
    let by_distance = || b.centre.distance_squared(eye).total_cmp(&a.centre.distance_squared(eye));
    fa.queue.cmp(&fb.queue).then_with(|| if fa.transparent() { by_distance() } else { Ordering::Equal })
}

type ForwardViews = (
    Entity,
    &'static MainEntity,
    &'static ExtractedView,
    &'static ViewDepthStencilTexture,
    &'static ViewTarget,
);

fn draw_forward(
    view: ViewQuery<ForwardViews, With<RrpCamera>>,
    extracted: Res<Extracted>,
    shared: Option<Res<Shared>>,
    mut cache: ResMut<Cache>,
    geometry: Geometry,
    device: Device,
    mut ctx: RenderContext,
) {
    let (view_entity, main, view, depth, target) = view.into_inner();
    let (Some(shared), Some(visible)) = (shared, extracted.visible.get(&main.id())) else {
        return;
    };
    let mut items: Vec<&Item> = visible.iter().filter_map(|&i| extracted.items.get(i)).filter(|i| i.source.forward.is_some()).collect();
    if items.is_empty() {
        return;
    }
    let eye = view.world_from_view.translation();
    items.sort_by(|a, b| forward_order(a, b, eye));
    let extent = target.main_texture().size();
    let constants = view_constants(view, (extent.width, extent.height), crate::view::VANILLA_FAR, &extracted);
    let gpu = device.gpu(&shared.defaults, (depth.texture().format(), target.main_texture_format()));
    let ready: Vec<_> = items.into_iter().filter_map(|item| geometry.drawable(&mut cache, &gpu, (view_entity, &constants), item)).collect();
    if ready.is_empty() {
        return;
    }
    let mut rp = ctx.command_encoder().begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("mat_xlate forward"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    ready.iter().for_each(|d| d.draw(&mut rp));
}
