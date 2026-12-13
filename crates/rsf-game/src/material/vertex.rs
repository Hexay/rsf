//! Unity UV2/UV3 for the RustSurface pipeline: mesh attributes Bevy has no slot for, fed to
//! `rust_surface_io.wesl` at locations 8/9 when a mesh carries them.

use bevy::mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef, VertexFormat};
use bevy::render::render_resource::{RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::{Shader, ShaderDefVal};
use bevy::asset::Handle;

pub const ATTRIBUTE_UV_2: MeshVertexAttribute =
    MeshVertexAttribute::new("Vertex_Uv2", 0x7a71_0002, VertexFormat::Float32x2);
pub const ATTRIBUTE_UV_3: MeshVertexAttribute =
    MeshVertexAttribute::new("Vertex_Uv3", 0x7a71_0003, VertexFormat::Float32x2);
/// `mesh::channels::Channels::unity_tangents`, read only by translated vertex stages.
pub const ATTRIBUTE_UNITY_TANGENT: MeshVertexAttribute =
    MeshVertexAttribute::new("Vertex_UnityTangent", 0x7a71_0004, VertexFormat::Snorm16x4);

/// Adds UV2/UV3 to the main pass's vertex buffer and shader defs when the mesh has them. Other
/// passes (prepass, shadows) run Bevy's own vertex shaders and are left alone.
pub fn add_extra_uvs(
    vertex_shader: &Handle<Shader>,
    descriptor: &mut RenderPipelineDescriptor,
    layout: &MeshVertexBufferLayoutRef,
) -> Result<(), SpecializedMeshPipelineError> {
    if descriptor.vertex.shader != *vertex_shader {
        return Ok(());
    }
    for (attr, location, def) in [(ATTRIBUTE_UV_2, 8, "RSF_UV2"), (ATTRIBUTE_UV_3, 9, "RSF_UV3")] {
        if !layout.0.contains(attr) {
            continue;
        }
        let extra = layout.0.get_layout(&[attr.at_shader_location(location)])?;
        let Some(buffer) = descriptor.vertex.buffers.first_mut() else {
            return Ok(());
        };
        buffer.attributes.extend(extra.attributes);
        let def = ShaderDefVal::from(def);
        descriptor.vertex.shader_defs.push(def.clone());
        if let Some(f) = &mut descriptor.fragment {
            f.shader_defs.push(def);
        }
    }
    Ok(())
}
