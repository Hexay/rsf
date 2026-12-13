//! `rsf_assets::typed::Mesh` -> Bevy meshes, one per submesh, in Bevy coordinates.

pub mod channels;

use crate::material::vertex::{ATTRIBUTE_UNITY_TANGENT, ATTRIBUTE_UV_2, ATTRIBUTE_UV_3};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues};
use channels::Channels;
use rsf_assets::typed::{self, SubMesh};
use std::io;

fn submesh(ch: &Channels, unity_tangents: Option<&[[i16; 4]]>, mesh: &typed::Mesh<'_>, sub: &SubMesh) -> Option<Mesh> {
    let (range, indices) = ch.submesh(mesh, sub)?;
    let mut out = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, ch.positions[range.clone()].to_vec());
    if let Some(v) = &ch.normals {
        out.insert_attribute(Mesh::ATTRIBUTE_NORMAL, v[range.clone()].to_vec());
    }
    if let Some(v) = &ch.tangents {
        out.insert_attribute(Mesh::ATTRIBUTE_TANGENT, v[range.clone()].to_vec());
    }
    if let Some(v) = unity_tangents {
        out.insert_attribute(ATTRIBUTE_UNITY_TANGENT, VertexAttributeValues::Snorm16x4(v[range.clone()].to_vec()));
    }
    if let Some(v) = &ch.uv0 {
        out.insert_attribute(Mesh::ATTRIBUTE_UV_0, v[range.clone()].to_vec());
    }
    if let Some(v) = &ch.uv1 {
        out.insert_attribute(Mesh::ATTRIBUTE_UV_1, v[range.clone()].to_vec());
    }
    for (v, attr) in ch.uv23.iter().zip([ATTRIBUTE_UV_2, ATTRIBUTE_UV_3]) {
        if let Some(v) = v {
            out.insert_attribute(attr, v[range.clone()].to_vec());
        }
    }
    if let Some(v) = &ch.colors {
        out.insert_attribute(Mesh::ATTRIBUTE_COLOR, v[range.clone()].to_vec());
    }
    if let Some((indices, weights)) = &ch.joints {
        let indices = VertexAttributeValues::Uint16x4(indices[range.clone()].to_vec());
        out.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, indices);
        out.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights[range.clone()].to_vec());
    }
    out.insert_indices(indices_for(indices, range.len()));
    if ch.normals.is_none() {
        out.compute_smooth_normals();
    }
    Some(out)
}

/// 16-bit indices whenever the submesh's vertex range allows it.
fn indices_for(indices: Vec<u32>, vertex_count: usize) -> Indices {
    if vertex_count <= u16::MAX as usize + 1 {
        Indices::U16(indices.into_iter().map(|i| i as u16).collect())
    } else {
        Indices::U32(indices)
    }
}

/// One Bevy mesh per submesh, `None` where a submesh isn't drawable as triangles; `skinned`
/// adds joint attributes.
pub fn to_bevy(mesh: &typed::Mesh<'_>, vertex_bytes: &[u8], skinned: bool) -> io::Result<Vec<Option<Mesh>>> {
    let ch = Channels::read(mesh, vertex_bytes, skinned)?;
    // Translated stages read a skinned mesh from the pre-pass's buffer (`mat_xlate::skin`).
    let unity_tangents = if skinned { None } else { ch.unity_tangents() };
    Ok(mesh.submeshes.iter().map(|sub| submesh(&ch, unity_tangents.as_deref(), mesh, sub)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_ranges_use_16_bit_indices() {
        assert!(matches!(indices_for(vec![0, 1, 2], 3), Indices::U16(_)));
        assert!(matches!(indices_for(vec![0, 1, 65535], 65536), Indices::U16(_)));
        assert!(matches!(indices_for(vec![0, 1, 65536], 65537), Indices::U32(_)));
    }
}
