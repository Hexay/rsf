//! RRP path: grass instances into the G-buffer (Core/Foliage's layout) in a pass of their own
//! right after bevy's deferred prepass, so the deferred lighting lights them with the rest
//! (`crate::rrp`). The forward grass pipeline under RRP_DEFERRED, with bevy's prepass view
//! bind group (the mesh view group binds the G-buffer for reading) and one Rgba32Uint target.

use super::draw::draw_instances;
use super::pipeline::{GrassPipeline, MATERIAL_GROUP, RRP_DEFERRED};
use super::{GrassBindGroups, GrassBuffer, GrassDraw};
use crate::rrp::RrpCamera;
use bevy::core_pipeline::deferred::node::late_deferred_prepass;
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MeshPipelineKey, PrepassPipeline, PrepassViewBindGroup, ViewKeyCache};
use bevy::prelude::*;
use bevy::render::mesh::RenderMesh;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture, ViewUniformOffset};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

#[derive(Resource)]
pub struct GrassDeferredPipeline {
    forward: GrassPipeline,
    view_layout: BindGroupLayoutDescriptor,
    empty_layout: BindGroupLayoutDescriptor,
}

/// This frame's G-buffer draws: (draw entity, pipeline).
#[derive(Resource, Default)]
struct GrassDeferredQueue(Vec<(Entity, CachedRenderPipelineId)>);

pub fn add_deferred(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<SpecializedMeshPipelines<GrassDeferredPipeline>>()
        .init_resource::<GrassDeferredQueue>()
        .add_systems(
            RenderStartup,
            init_pipeline
                .after(super::pipeline::init_grass_pipeline)
                .after(bevy::pbr::init_prepass_pipeline),
        )
        .add_systems(Render, queue.in_set(RenderSystems::QueueMeshes))
        .add_systems(
            Core3d,
            grass_gbuffer
                .after(late_deferred_prepass)
                .in_set(Core3dSystems::Prepass),
        );
}

fn init_pipeline(
    mut commands: Commands,
    forward: Res<GrassPipeline>,
    prepass: Res<PrepassPipeline>,
) {
    commands.insert_resource(GrassDeferredPipeline {
        forward: forward.clone(),
        view_layout: prepass.view_layout_no_motion_vectors.clone(),
        empty_layout: prepass.empty_layout.clone(),
    });
}

impl SpecializedMeshPipeline for GrassDeferredPipeline {
    type Key = MeshPipelineKey;

    fn specialize(
        &self,
        key: Self::Key,
        layout: &MeshVertexBufferLayoutRef,
    ) -> Result<RenderPipelineDescriptor, SpecializedMeshPipelineError> {
        let mut d = self.forward.specialize(key, layout)?;
        d.label = Some("grass_gbuffer_pipeline".into());
        d.layout = vec![
            self.view_layout.clone(),
            self.empty_layout.clone(),
            self.forward.material_layout.clone(),
        ];
        d.vertex.shader_defs.push(RRP_DEFERRED.into());
        if let Some(f) = d.fragment.as_mut() {
            f.shader_defs.push(RRP_DEFERRED.into());
            f.targets = vec![Some(ColorTargetState {
                format: TextureFormat::Rgba32Uint,
                blend: None,
                write_mask: ColorWrites::ALL,
            })];
        }
        Ok(d)
    }
}

#[expect(clippy::too_many_arguments, reason = "render system with many inputs")]
fn queue(
    pipeline: Res<GrassDeferredPipeline>,
    mut pipelines: ResMut<SpecializedMeshPipelines<GrassDeferredPipeline>>,
    cache: Res<PipelineCache>,
    meshes: Res<RenderAssets<RenderMesh>>,
    groups: Res<GrassBindGroups>,
    draws: Query<(Entity, &GrassDraw), With<GrassBuffer>>,
    views: Query<&ExtractedView, With<RrpCamera>>,
    view_keys: Res<ViewKeyCache>,
    mut out: ResMut<GrassDeferredQueue>,
) {
    out.0.clear();
    // One RRP camera: its key specializes every draw.
    let Some(&view_key) = views.iter().find_map(|v| view_keys.get(&v.retained_view_entity)) else {
        return;
    };
    for (entity, d) in &draws {
        let ready = groups.0.get(d.material as usize).is_some_and(Option::is_some);
        let Some(mesh) = meshes.get(d.mesh).filter(|_| d.visible && ready) else {
            continue;
        };
        let key = view_key
            | MeshPipelineKey::from_primitive_topology_and_strip_index(
                mesh.primitive_topology(),
                mesh.index_format(),
            );
        if let Ok(id) = pipelines.specialize(&cache, &pipeline, key, &mesh.layout) {
            out.0.push((entity, id));
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "render system with many inputs")]
fn grass_gbuffer(
    view: ViewQuery<
        (&ViewPrepassTextures, &ViewDepthStencilTexture, &ViewUniformOffset),
        With<RrpCamera>,
    >,
    queue: Res<GrassDeferredQueue>,
    draws: Query<(&GrassDraw, &GrassBuffer)>,
    groups: Res<GrassBindGroups>,
    view_group: Res<PrepassViewBindGroup>,
    cache: Res<PipelineCache>,
    (meshes, allocator): (Res<RenderAssets<RenderMesh>>, Res<MeshAllocator>),
    mut ctx: RenderContext,
) {
    let (textures, depth, offset) = view.into_inner();
    let (Some(deferred), Some(view_bg)) = (&textures.deferred, &view_group.no_motion_vectors) else {
        return;
    };
    if queue.0.is_empty() {
        return;
    }
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("grass_gbuffer"),
        color_attachments: &[Some(deferred.get_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_bind_group(0, view_bg, &[offset.offset]);
    pass.set_bind_group(1, &view_group.empty_bind_group, &[]);
    for (entity, id) in &queue.0 {
        let (Ok((d, buf)), Some(p)) = (draws.get(*entity), cache.get_render_pipeline(*id)) else {
            continue;
        };
        let Some(group) = groups.0.get(d.material as usize).and_then(Option::as_ref) else {
            continue;
        };
        pass.set_render_pipeline(p);
        pass.set_bind_group(MATERIAL_GROUP, group, &[]);
        draw_instances(&mut pass, &meshes, &allocator, d, buf);
    }
}
