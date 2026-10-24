//! Vanilla's caster-side shadow bias on our casters (`assets/shaders/rrp_caster.wesl`): the
//! RustSurface and terrain materials use it as their prepass vertex stage, which bevy only runs
//! for shadow views (the camera's prepass is the deferred one). In directional shadow pipelines
//! on the RRP path it adds the vertex normal and RRP's per-cascade
//! `SetGlobalDepthBias(1, 1)` (sign flipped for reverse Z). docs/client/FIDELITY.md § RRP shadows.

use super::shaders::CASTER;
use bevy::mesh::{Mesh, MeshVertexBufferLayoutRef};
use bevy::pbr::MeshPipelineKey;
use bevy::render::render_resource::{
    DepthBiasState, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderDefVal;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set once at startup when RRP's sun shadow is on; the PBR path keeps bevy's receiver-side bias.
static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

/// For a material's prepass `specialize`: adds the caster bias to directional shadow pipelines
/// that run [`CASTER`].
pub fn specialize(
    descriptor: &mut RenderPipelineDescriptor,
    layout: &MeshVertexBufferLayoutRef,
    mesh_key: MeshPipelineKey,
) -> Result<(), SpecializedMeshPipelineError> {
    if !ENABLED.load(Ordering::Relaxed)
        || descriptor.vertex.shader != CASTER
        || !mesh_key.contains(MeshPipelineKey::UNCLIPPED_DEPTH_ORTHO)
        || !layout.0.contains(Mesh::ATTRIBUTE_NORMAL)
    {
        return Ok(());
    }
    let normal = layout
        .0
        .get_layout(&[Mesh::ATTRIBUTE_NORMAL.at_shader_location(10)])?;
    if let Some(buffer) = descriptor.vertex.buffers.first_mut() {
        buffer.attributes.extend(normal.attributes);
        descriptor
            .vertex
            .shader_defs
            .push(ShaderDefVal::from("RSF_CASTER_BIAS"));
    }
    if let Some(depth) = &mut descriptor.depth_stencil {
        depth.bias = DepthBiasState {
            constant: -1,
            slope_scale: -1.0,
            clamp: 0.0,
        };
    }
    Ok(())
}
