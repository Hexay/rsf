//! Queues each visible `GrassDraw` as a transparent-phase item (sorted by chunk centre) and
//! draws its LOD mesh once per instance. The draws are not `Mesh3d` entities, so bevy's batching
//! leaves them alone; mesh buffers come straight from the mesh allocator by asset id.

use super::pipeline::{GrassPipeline, MATERIAL_GROUP};
use super::{GrassBindGroups, GrassBuffer, GrassDraw};
use bevy::core_pipeline::core_3d::{Transparent3d, TransparentSortingInfo3d};
use bevy::ecs::system::SystemParamItem;
use bevy::ecs::system::lifetimeless::{Read, SRes};
use bevy::pbr::{MeshPipelineKey, SetMeshViewBindGroup, SetMeshViewBindingArrayBindGroup, ViewKeyCache};
use bevy::prelude::*;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::{
    AddRenderCommand, DrawFunctions, PhaseItem, PhaseItemExtraIndex, RenderCommand,
    RenderCommandResult, SetItemPipeline, TrackedRenderPass, ViewSortedRenderPhases,
};
use bevy::render::render_resource::{PipelineCache, SpecializedMeshPipelines};
use bevy::render::sync_world::MainEntity;
use bevy::render::view::ExtractedView;
use bevy::app::SubApp;

type DrawGrass = (
    SetItemPipeline,
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    SetGrassMaterial,
    DrawGrassInstanced,
);

pub fn add_draw_command(render_app: &mut SubApp) {
    render_app.add_render_command::<Transparent3d, DrawGrass>();
}

#[allow(clippy::too_many_arguments)]
pub fn queue_grass(
    draw_functions: Res<DrawFunctions<Transparent3d>>,
    pipeline: Res<GrassPipeline>,
    mut pipelines: ResMut<SpecializedMeshPipelines<GrassPipeline>>,
    cache: Res<PipelineCache>,
    meshes: Res<RenderAssets<RenderMesh>>,
    groups: Res<GrassBindGroups>,
    draws: Query<(Entity, &MainEntity, &GrassDraw), With<GrassBuffer>>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    views: Query<&ExtractedView, (Without<crate::rrp::RrpCamera>, Without<crate::rrp::ProbeCamera>)>,
    view_keys: Res<ViewKeyCache>,
) {
    let draw = draw_functions.read().id::<DrawGrass>();
    // RRP views get the grass in their G-buffer instead (`super::deferred`).
    for view in &views {
        let (Some(phase), Some(&view_key)) = (
            phases.get_mut(&view.retained_view_entity),
            view_keys.get(&view.retained_view_entity),
        ) else {
            continue;
        };
        for (entity, main, d) in &draws {
            let ready = groups.0.get(d.material as usize).is_some_and(Option::is_some);
            let Some(mesh) = meshes.get(d.mesh).filter(|_| d.visible && ready) else {
                continue;
            };
            let key = view_key
                | MeshPipelineKey::from_primitive_topology_and_strip_index(
                    mesh.primitive_topology(),
                    mesh.index_format(),
                );
            let Ok(id) = pipelines.specialize(&cache, &pipeline, key, &mesh.layout) else {
                continue;
            };
            phase.add_transient(Transparent3d {
                sorting_info: TransparentSortingInfo3d::Sorted {
                    mesh_center: d.center,
                    depth_bias: 0.0,
                },
                entity: (entity, *main),
                pipeline: id,
                draw_function: draw,
                distance: 0.0,
                batch_range: 0..1,
                extra_index: PhaseItemExtraIndex::None,
                indexed: mesh.indexed(),
            });
        }
    }
}

pub struct SetGrassMaterial;

impl<P: PhaseItem> RenderCommand<P> for SetGrassMaterial {
    type Param = SRes<GrassBindGroups>;
    type ViewQuery = ();
    type ItemQuery = Read<GrassDraw>;

    fn render<'w>(
        _item: &P,
        _view: (),
        draw: Option<&'w GrassDraw>,
        groups: SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let groups = groups.into_inner();
        let Some(group) = draw.and_then(|d| groups.0.get(d.material as usize)?.as_ref()) else {
            return RenderCommandResult::Skip;
        };
        pass.set_bind_group(MATERIAL_GROUP, group, &[]);
        RenderCommandResult::Success
    }
}

pub struct DrawGrassInstanced;

impl<P: PhaseItem> RenderCommand<P> for DrawGrassInstanced {
    type Param = (SRes<RenderAssets<RenderMesh>>, SRes<MeshAllocator>);
    type ViewQuery = ();
    type ItemQuery = (Read<GrassDraw>, Read<GrassBuffer>);

    fn render<'w>(
        _item: &P,
        _view: (),
        item: Option<(&'w GrassDraw, &'w GrassBuffer)>,
        (meshes, allocator): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let Some((d, buf)) = item else {
            return RenderCommandResult::Skip;
        };
        if draw_instances(pass, meshes.into_inner(), allocator.into_inner(), d, buf) {
            RenderCommandResult::Success
        } else {
            RenderCommandResult::Skip
        }
    }
}

/// Binds the draw's mesh and instance buffers and draws every instance; false when the mesh
/// is not on the GPU.
pub fn draw_instances<'w>(
    pass: &mut TrackedRenderPass<'w>,
    meshes: &'w RenderAssets<RenderMesh>,
    allocator: &'w MeshAllocator,
    d: &GrassDraw,
    buf: &'w GrassBuffer,
) -> bool {
    let (Some(mesh), Some(vertices)) = (meshes.get(d.mesh), allocator.mesh_vertex_slice(&d.mesh))
    else {
        return false;
    };
    pass.set_vertex_buffer(0, vertices.buffer.slice(..));
    pass.set_vertex_buffer(1, buf.buffer.slice(..));
    match &mesh.buffer_info {
        RenderMeshBufferInfo::Indexed {
            index_format,
            count,
        } => {
            let Some(indices) = allocator.mesh_index_slice(&d.mesh) else {
                return false;
            };
            pass.set_index_buffer(indices.buffer.slice(..), *index_format);
            pass.draw_indexed(
                indices.range.start..indices.range.start + count,
                vertices.range.start as i32,
                0..buf.len,
            );
        }
        RenderMeshBufferInfo::NonIndexed => pass.draw(vertices.range.clone(), 0..buf.len),
    }
    true
}
