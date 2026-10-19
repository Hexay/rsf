//! `rsf_assets::typed::Mesh` -> Bevy meshes, one per submesh, in Bevy coordinates.

use crate::convert;
use crate::material::vertex::{ATTRIBUTE_UV_2, ATTRIBUTE_UV_3};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
use rsf_assets::typed::{self, Attribute, SubMesh};
use std::io;

/// Unity `MeshTopology::Triangles`; quads, lines and points are skipped.
const TOPOLOGY_TRIANGLES: i32 = 0;

/// Every channel the bring-up renderer uses, decoded and converted once per mesh.
struct Channels {
    positions: Vec<[f32; 3]>,
    normals: Option<Vec<[f32; 3]>>,
    tangents: Option<Vec<[f32; 4]>>,
    uv0: Option<Vec<[f32; 2]>>,
    uv1: Option<Vec<[f32; 2]>>,
    /// UV2, UV3 (Blend 4-Way layers can pick them).
    uv23: [Option<Vec<[f32; 2]>>; 2],
    colors: Option<Vec<[f32; 4]>>,
}

impl Channels {
    fn read(mesh: &typed::Mesh<'_>, vertex_bytes: &[u8]) -> io::Result<Self> {
        let layout = mesh.layout()?;
        let v = layout.bind(vertex_bytes)?;
        let positions = v
            .attribute(Attribute::Position)
            .ok_or_else(|| io::Error::other(format!("mesh {} has no positions", mesh.name)))?
            .to_f32::<3>()
            .into_iter()
            .map(convert::position)
            .collect();
        Ok(Self {
            positions,
            normals: v.attribute(Attribute::Normal).map(|a| {
                a.to_f32::<3>()
                    .into_iter()
                    .map(convert::direction)
                    .collect()
            }),
            tangents: v
                .attribute(Attribute::Tangent)
                .map(|a| a.to_f32::<4>().into_iter().map(convert::tangent).collect()),
            uv0: v
                .attribute(Attribute::TexCoord(0))
                .map(|a| a.to_f32::<2>().into_iter().map(convert::uv).collect()),
            uv1: v
                .attribute(Attribute::TexCoord(1))
                .map(|a| a.to_f32::<2>().into_iter().map(convert::uv).collect()),
            uv23: [2, 3].map(|set| {
                v.attribute(Attribute::TexCoord(set))
                    .map(|a| a.to_f32::<2>().into_iter().map(convert::uv).collect())
            }),
            colors: v.attribute(Attribute::Color).map(|a| a.to_f32::<4>()),
        })
    }

    /// One submesh: the vertex range it spans, indices rebased onto it and winding flipped.
    fn submesh(&self, mesh: &typed::Mesh<'_>, sub: &SubMesh) -> Option<Mesh> {
        if sub.topology != TOPOLOGY_TRIANGLES || sub.index_count < 3 {
            return None;
        }
        let mut indices = mesh.submesh_indices(sub);
        let n = self.positions.len() as u32;
        let (lo, hi) = (
            sub.first_vertex,
            sub.first_vertex.saturating_add(sub.vertex_count),
        );
        // Fall back to the whole buffer when the submesh's declared range doesn't hold its indices.
        let range = if hi <= n && indices.iter().all(|&i| (lo..hi).contains(&i)) {
            lo as usize..hi as usize
        } else if indices.iter().all(|&i| i < n) {
            0..n as usize
        } else {
            return None;
        };
        let base = range.start as u32;
        indices.iter_mut().for_each(|i| *i -= base);
        indices.truncate(indices.len() / 3 * 3);
        convert::flip_winding(&mut indices);

        let mut out = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            self.positions[range.clone()].to_vec(),
        );
        if let Some(v) = &self.normals {
            out.insert_attribute(Mesh::ATTRIBUTE_NORMAL, v[range.clone()].to_vec());
        }
        if let Some(v) = &self.tangents {
            out.insert_attribute(Mesh::ATTRIBUTE_TANGENT, v[range.clone()].to_vec());
        }
        if let Some(v) = &self.uv0 {
            out.insert_attribute(Mesh::ATTRIBUTE_UV_0, v[range.clone()].to_vec());
        }
        if let Some(v) = &self.uv1 {
            out.insert_attribute(Mesh::ATTRIBUTE_UV_1, v[range.clone()].to_vec());
        }
        for (v, attr) in self.uv23.iter().zip([ATTRIBUTE_UV_2, ATTRIBUTE_UV_3]) {
            if let Some(v) = v {
                out.insert_attribute(attr, v[range.clone()].to_vec());
            }
        }
        if let Some(v) = &self.colors {
            out.insert_attribute(Mesh::ATTRIBUTE_COLOR, v[range.clone()].to_vec());
        }
        out.insert_indices(indices_for(indices, range.len()));
        if self.normals.is_none() {
            out.compute_smooth_normals();
        }
        Some(out)
    }
}

/// 16-bit indices whenever the submesh's vertex range allows it.
fn indices_for(indices: Vec<u32>, vertex_count: usize) -> Indices {
    if vertex_count <= u16::MAX as usize + 1 {
        Indices::U16(indices.into_iter().map(|i| i as u16).collect())
    } else {
        Indices::U32(indices)
    }
}

/// One Bevy mesh per submesh, `None` where a submesh isn't drawable as triangles.
pub fn to_bevy(mesh: &typed::Mesh<'_>, vertex_bytes: &[u8]) -> io::Result<Vec<Option<Mesh>>> {
    let ch = Channels::read(mesh, vertex_bytes)?;
    Ok(mesh
        .submeshes
        .iter()
        .map(|sub| ch.submesh(mesh, sub))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_ranges_use_16_bit_indices() {
        assert!(matches!(indices_for(vec![0, 1, 2], 3), Indices::U16(_)));
        assert!(matches!(
            indices_for(vec![0, 1, 65535], 65536),
            Indices::U16(_)
        ));
        assert!(matches!(
            indices_for(vec![0, 1, 65536], 65537),
            Indices::U32(_)
        ));
    }
}
