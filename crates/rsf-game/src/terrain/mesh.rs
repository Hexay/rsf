//! One terrain patch: a `PATCH x PATCH` quad grid over a square of height cells, every `step`-th
//! vertex, with skirts hanging from its four edges to hide cracks against coarser or finer
//! neighbours. Built in Unity space, then converted (`convert`) like every imported mesh.

use super::heights::Heights;
use crate::convert;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};

/// Quads per patch side.
pub const PATCH: u32 = 32;

/// A quadtree node: the square of `cells` height cells from vertex `(x0, z0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeKey {
    pub x0: u32,
    pub z0: u32,
    pub cells: u32,
}

impl NodeKey {
    pub fn step(self) -> u32 {
        (self.cells / PATCH).max(1)
    }

    pub fn children(self) -> [NodeKey; 4] {
        let h = self.cells / 2;
        [(0, 0), (h, 0), (0, h), (h, h)].map(|(dx, dz)| NodeKey {
            x0: self.x0 + dx,
            z0: self.z0 + dz,
            cells: h,
        })
    }
}

/// Largest gap between the edge as this step draws it and the full-resolution heights.
fn edge_error(h: &Heights, key: NodeKey, step: u32) -> f32 {
    let mut worst = 0f32;
    let line = |worst: &mut f32, at: &dyn Fn(u32) -> f32| {
        let mut a = 0;
        while a < key.cells {
            let (h0, h1) = (at(a), at(a + step));
            for k in 1..step {
                let t = k as f32 / step as f32;
                *worst = worst.max((h0 + (h1 - h0) * t - at(a + k)).abs());
            }
            a += step;
        }
    };
    let (x0, z0, n) = (key.x0 as usize, key.z0 as usize, key.cells as usize);
    for z in [z0, z0 + n] {
        line(&mut worst, &|a| h.at(x0 + a as usize, z));
    }
    for x in [x0, x0 + n] {
        line(&mut worst, &|a| h.at(x, z0 + a as usize));
    }
    worst
}

/// Skirt depth: covers neighbours up to two levels coarser than this patch.
fn skirt_depth(h: &Heights, key: NodeKey) -> f32 {
    let step = key.step();
    edge_error(h, key, step) + edge_error(h, key, (step * 4).min(key.cells)) + h.cell()
}

/// The patch mesh: positions, normals (from the full-resolution grid, so coarse patches keep
/// fine shading), UV0 = normalised map position (the control/biome/alpha maps' space).
pub fn patch_mesh(h: &Heights, key: NodeKey) -> Mesh {
    let step = key.step() as usize;
    let side = PATCH as usize + 1;
    let last = h.last() as f32;
    let mut pos = Vec::with_capacity(side * side + 4 * side);
    let mut nrm = Vec::with_capacity(pos.capacity());
    let mut uv = Vec::with_capacity(pos.capacity());
    let grid = |a: usize, b: usize| {
        (
            (key.x0 as usize + a * step).min(h.last()),
            (key.z0 as usize + b * step).min(h.last()),
        )
    };
    for b in 0..side {
        for a in 0..side {
            let (x, z) = grid(a, b);
            let (ux, uz) = h.unity_xz(x, z);
            pos.push([ux, h.at(x, z), uz]);
            nrm.push(h.normal(x, z));
            uv.push([x as f32 / last, z as f32 / last]);
        }
    }
    let mut idx: Vec<u32> = Vec::with_capacity(PATCH as usize * PATCH as usize * 6 + 4 * side * 12);
    let v = |a: usize, b: usize| (b * side + a) as u32;
    for b in 0..side - 1 {
        for a in 0..side - 1 {
            // Unity front faces: cross(b - a, c - a) points up; diagonal (a,b)-(a+1,b+1).
            idx.extend([v(a, b), v(a, b + 1), v(a + 1, b + 1)]);
            idx.extend([v(a, b), v(a + 1, b + 1), v(a + 1, b)]);
        }
    }
    let depth = skirt_depth(h, key);
    let edges: [Vec<u32>; 4] = [
        (0..side).map(|a| v(a, 0)).collect(),
        (0..side).map(|a| v(a, side - 1)).collect(),
        (0..side).map(|b| v(0, b)).collect(),
        (0..side).map(|b| v(side - 1, b)).collect(),
    ];
    for edge in edges {
        let base = pos.len() as u32;
        for &top in &edge {
            let [x, y, z] = pos[top as usize];
            pos.push([x, y - depth, z]);
            nrm.push(nrm[top as usize]);
            uv.push(uv[top as usize]);
        }
        for i in 0..edge.len() - 1 {
            let (t0, t1) = (edge[i], edge[i + 1]);
            let (s0, s1) = (base + i as u32, base + i as u32 + 1);
            // Both windings: which side faces out depends on the edge; a skirt is cheap.
            idx.extend([t0, t1, s0, t1, s1, s0, t0, s0, t1, t1, s0, s1]);
        }
    }
    let pos: Vec<[f32; 3]> = pos.into_iter().map(convert::position).collect();
    let nrm: Vec<[f32; 3]> = nrm.into_iter().map(convert::direction).collect();
    convert::flip_winding(&mut idx);
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(idx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;
    use bevy::prelude::Vec3;

    fn bumpy(res: usize) -> Heights {
        let shorts: Vec<u8> = (0..res * res)
            .flat_map(|i| (((i * 7919) % 2000) as i16 + 16000).to_le_bytes())
            .collect();
        Heights::from_layer(1000, &shorts).unwrap_or_else(|| panic!("square"))
    }

    #[test]
    fn children_tile_the_parent() {
        let k = NodeKey {
            x0: 64,
            z0: 0,
            cells: 128,
        };
        let c = k.children();
        assert_eq!(
            c[3],
            NodeKey {
                x0: 128,
                z0: 64,
                cells: 64
            }
        );
        assert_eq!(k.step(), 4);
        assert_eq!(c[0].step(), 2);
    }

    #[test]
    fn patch_faces_up_in_bevy_space() {
        let h = bumpy(129);
        let m = patch_mesh(
            &h,
            NodeKey {
                x0: 0,
                z0: 0,
                cells: 64,
            },
        );
        let Some(VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions")
        };
        let Some(Indices::U32(i)) = m.indices() else {
            panic!("indices")
        };
        let t = |n: usize| Vec3::from_array(p[i[n] as usize]);
        let up = (t(1) - t(0)).cross(t(2) - t(0));
        assert!(up.y > 0.0, "first grid triangle faces {up}");
        assert_eq!(p.len(), 33 * 33 + 4 * 33);
    }

    #[test]
    fn skirts_cover_coarser_edges() {
        let h = bumpy(129);
        let k = NodeKey {
            x0: 0,
            z0: 0,
            cells: 32,
        };
        assert!(skirt_depth(&h, k) >= edge_error(&h, k, 4));
        assert_eq!(edge_error(&h, k, 1), 0.0, "full resolution has no error");
    }
}
