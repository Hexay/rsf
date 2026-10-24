//! Render-world side of the grass: `GrassDraw` entities (one LOD mesh, one material, one
//! instance list) are extracted, their instance buffers built once per list, material bind
//! groups built once their images are on the GPU, then queued into the transparent 3D phase
//! (alpha-tested with depth writes) and drawn instanced (`draw`); on the RRP path into the
//! G-buffer instead (`deferred`).

mod deferred;
mod draw;
mod pipeline;

use super::place::GrassInstance;
use super::{GrassMaterials, GrassParams};
use bevy::ecs::query::QueryItem;
use bevy::pbr::MeshPipelineSystems;
use bevy::prelude::*;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, Buffer, BufferInitDescriptor, BufferUsages, PipelineCache,
    SpecializedMeshPipelines,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::sync_component::SyncComponent;
use bevy::render::texture::GpuImage;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use pipeline::{GrassPipeline, init_grass_pipeline, insert_grass_shader};
use std::sync::Arc;

/// One draw: a placement's instances in one chunk.
#[derive(Component, Clone)]
pub struct GrassDraw {
    pub mesh: AssetId<Mesh>,
    pub material: u32,
    /// Index into `GrassSet`'s placements.
    pub placement: u32,
    pub instances: Arc<[GrassInstance]>,
    /// Bevy-space chunk centre, for sorting.
    pub center: Vec3,
    pub visible: bool,
}

impl SyncComponent<RenderApp> for GrassDraw {
    type Target = Self;
}

impl ExtractComponent<RenderApp> for GrassDraw {
    type QueryData = &'static GrassDraw;
    type QueryFilter = ();
    type Out = Self;

    fn extract_component(item: QueryItem<'_, '_, Self::QueryData>) -> Option<Self> {
        Some(item.clone())
    }
}

/// The GPU copy of a draw's instances; rebuilt when the list changes.
#[derive(Component)]
pub struct GrassBuffer {
    buffer: Buffer,
    len: u32,
    source: Arc<[GrassInstance]>,
}

/// Material bind groups by index; None until its images are uploaded.
#[derive(Resource, Default)]
pub struct GrassBindGroups(pub Vec<Option<BindGroup>>);

pub struct GrassRenderPlugin;

impl Plugin for GrassRenderPlugin {
    fn build(&self, app: &mut App) {
        insert_grass_shader(&mut app.world_mut().resource_mut::<Assets<Shader>>());
        app.add_plugins((
            ExtractComponentPlugin::<GrassDraw>::default(),
            ExtractResourcePlugin::<GrassMaterials>::default(),
        ));
        deferred::add_deferred(app);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        draw::add_draw_command(render_app);
        render_app
            .init_resource::<SpecializedMeshPipelines<GrassPipeline>>()
            .init_resource::<GrassBindGroups>()
            .add_systems(RenderStartup, init_grass_pipeline.after(MeshPipelineSystems))
            .add_systems(
                Render,
                (
                    prepare_grass_buffers.in_set(RenderSystems::PrepareResources),
                    prepare_grass_bind_groups.in_set(RenderSystems::PrepareBindGroups),
                    draw::queue_grass.in_set(RenderSystems::QueueMeshes),
                ),
            );
    }
}

fn prepare_grass_buffers(
    mut commands: Commands,
    draws: Query<(Entity, &GrassDraw, Option<&GrassBuffer>)>,
    device: Res<RenderDevice>,
) {
    for (e, d, have) in &draws {
        if have.is_some_and(|b| Arc::ptr_eq(&b.source, &d.instances)) {
            continue;
        }
        let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("grass instances"),
            contents: bytemuck::cast_slice(&d.instances),
            usage: BufferUsages::VERTEX,
        });
        commands.entity(e).insert(GrassBuffer {
            buffer,
            len: d.instances.len() as u32,
            source: d.instances.clone(),
        });
    }
}

fn prepare_grass_bind_groups(
    materials: Res<GrassMaterials>,
    mut groups: ResMut<GrassBindGroups>,
    pipeline: Res<GrassPipeline>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
) {
    if materials.is_changed() {
        groups.0 = vec![None; materials.0.len()];
    }
    if groups.0.iter().all(Option::is_some) {
        return;
    }
    let layout = cache.get_bind_group_layout(&pipeline.material_layout);
    for (slot, m) in groups.0.iter_mut().zip(&materials.0) {
        if slot.is_some() {
            continue;
        }
        let views: Option<Vec<_>> = m.images.iter().map(|h| images.get(h)).collect();
        let Some(views) = views else { continue };
        let params = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("grass params"),
            contents: bytemuck::bytes_of::<GrassParams>(&m.params),
            usage: BufferUsages::UNIFORM,
        });
        *slot = Some(device.create_bind_group(
            "grass_material",
            &layout,
            &BindGroupEntries::sequential((
                params.as_entire_binding(),
                &views[0].texture_view,
                &views[1].texture_view,
                &views[2].texture_view,
                &pipeline.sampler,
            )),
        ));
    }
}
