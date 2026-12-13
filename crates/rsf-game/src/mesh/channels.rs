//! A Unity mesh's vertex channels decoded and converted to Bevy coordinates once per mesh, and
//! each submesh's vertex range and indices. Bevy-free: shader-oracle's `xlate-mesh` feeds the
//! translated vertex stage from these same streams.

use crate::convert;
use rsf_assets::typed::{self, Attribute, SubMesh};
use std::io;
use std::ops::Range;

/// Unity `MeshTopology::Triangles`; quads, lines and points are skipped.
const TOPOLOGY_TRIANGLES: i32 = 0;

pub struct Channels {
    pub positions: Vec<[f32; 3]>,
    pub normals: Option<Vec<[f32; 3]>>,
    pub tangents: Option<Vec<[f32; 4]>>,
    pub uv0: Option<Vec<[f32; 2]>>,
    pub uv1: Option<Vec<[f32; 2]>>,
    /// UV2, UV3 (Blend 4-Way layers can pick them).
    pub uv23: [Option<Vec<[f32; 2]>>; 2],
    pub colors: Option<Vec<[f32; 4]>>,
    /// Only for meshes a SkinnedMeshRenderer draws.
    pub joints: Option<Joints>,
}

/// Per vertex: joint indices and normalised weights.
pub type Joints = (Vec<[u16; 4]>, Vec<[f32; 4]>);

/// Unity's up-to-4 blend indices/weights per vertex; no weight channel means one bone at 1.
fn joints(v: &typed::Vertices<'_, '_>) -> Option<Joints> {
    let idx = v.attribute(Attribute::BlendIndices)?;
    let weights = v.attribute(Attribute::BlendWeight);
    let indices = idx.to_u32::<4>().into_iter().map(|i| i.map(|j| j as u16));
    let n = idx.components();
    let weights = (0..idx.len()).map(|i| {
        let mut w = weights.map_or([1.0, 0.0, 0.0, 0.0], |a| a.f32::<4>(i));
        w.iter_mut().skip(n).for_each(|x| *x = 0.0);
        let sum: f32 = w.iter().sum();
        if sum > 0.0 {
            w.map(|x| x / sum)
        } else {
            [1.0, 0.0, 0.0, 0.0]
        }
    });
    Some((indices.collect(), weights.collect()))
}

impl Channels {
    pub fn read(mesh: &typed::Mesh<'_>, vertex_bytes: &[u8], skinned: bool) -> io::Result<Self> {
        let layout = mesh.layout()?;
        let v = layout.bind(vertex_bytes)?;
        let positions = v
            .attribute(Attribute::Position)
            .ok_or_else(|| io::Error::other(format!("mesh {} has no positions", mesh.name)))?
            .to_f32::<3>()
            .into_iter()
            .map(convert::position)
            .collect();
        let uv = |set| v.attribute(Attribute::TexCoord(set)).map(|a| a.to_f32::<2>().into_iter().map(convert::uv).collect());
        Ok(Self {
            positions,
            normals: v.attribute(Attribute::Normal).map(|a| a.to_f32::<3>().into_iter().map(convert::direction).collect()),
            tangents: v.attribute(Attribute::Tangent).map(|a| a.to_f32::<4>().into_iter().map(convert::tangent).collect()),
            uv0: uv(0),
            uv1: uv(1),
            uv23: [uv(2), uv(3)],
            colors: v.attribute(Attribute::Color).map(|a| a.to_f32::<4>()),
            joints: if skinned { joints(&v) } else { None },
        })
    }

    /// `tangents` with Unity's handedness sign, as signed normalised 16-bit: vanilla's vertex
    /// stages build the bitangent from `w` alone. See docs/client/MATERIALS-XLATE.md § Tangents.
    pub fn unity_tangents(&self) -> Option<Vec<[i16; 4]>> {
        let snorm = |x: f32| (x.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let tangents = self.tangents.as_ref()?;
        Some(tangents.iter().map(|&[x, y, z, w]| [x, y, z, -w].map(snorm)).collect())
    }

    /// One submesh: the vertex range it spans, and its indices rebased onto it with the winding
    /// flipped. None: not drawable as triangles.
    pub fn submesh(&self, mesh: &typed::Mesh<'_>, sub: &SubMesh) -> Option<(Range<usize>, Vec<u32>)> {
        if sub.topology != TOPOLOGY_TRIANGLES || sub.index_count < 3 {
            return None;
        }
        let mut indices = mesh.submesh_indices(sub);
        let n = self.positions.len() as u32;
        let (lo, hi) = (sub.first_vertex, sub.first_vertex.saturating_add(sub.vertex_count));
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
        Some((range, indices))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joint_weights_normalise_and_default_to_one_bone() -> io::Result<()> {
        use rsf_assets::typed::{ChannelInfo, VertexLayout};
        let mut channels = vec![ChannelInfo::default(); Attribute::COUNT];
        channels[12] = ChannelInfo { stream: 0, offset: 0, format: 0, dimension: 4 };
        channels[13] = ChannelInfo { stream: 0, offset: 16, format: 6, dimension: 4 };
        let layout = VertexLayout::new(&channels, 2)?;
        let mut data = Vec::new();
        for (w, i) in [([2.0f32, 2.0, 0.0, 0.0], [3u8, 7, 0, 0]), ([0.0; 4], [5, 0, 0, 0])] {
            w.iter().for_each(|x| data.extend_from_slice(&x.to_le_bytes()));
            data.extend_from_slice(&i);
        }
        let (idx, w) = joints(&layout.bind(&data)?).ok_or(io::ErrorKind::NotFound)?;
        assert_eq!(idx, vec![[3, 7, 0, 0], [5, 0, 0, 0]]);
        assert_eq!(w, vec![[0.5, 0.5, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]]);
        Ok(())
    }
}
