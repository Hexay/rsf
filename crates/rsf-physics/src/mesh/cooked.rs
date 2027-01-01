//! A convex mesh as PhysX's GJK reads it: the cooked vertices, `mInternal`'s extents behind the margins, and the
//! hill-climbing tables a hull of more than 32 vertices has (`BigConvexRawData`).

use crate::math::Vec3;
use crate::narrow::aos;

/// `BigConvexRawData`, less what no query reads (the farthest-vertex half of the samples).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tables {
    pub subdiv: u16,
    /// Per cube map cell, the vertex a climb starts at: `6 · subdiv²`.
    pub samples: Vec<u8>,
    /// Per vertex, its neighbours' count and where they start in `adjacent`.
    pub valencies: Vec<(u16, u16)>,
    pub adjacent: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cooked {
    pub vertices: Vec<Vec3>,
    /// `mInternal.mExtents`.
    pub extents: Vec3,
    pub tables: Option<Tables>,
}

impl Cooked {
    /// `ConvexHullV::supportVertexIndex`: the vertex furthest along `dir`, both unscaled.
    pub fn furthest(&self, dir: Vec3) -> Vec3 {
        let i = match &self.tables {
            Some(t) => self.climb(t, dir),
            None => self.search(dir),
        };
        self.vertices[i]
    }

    /// `bruteForceSearch`.
    fn search(&self, dir: Vec3) -> usize {
        let (mut best, mut max) = (0, self.vertices[0].dot(dir));
        for (i, v) in self.vertices.iter().enumerate().skip(1) {
            let d = v.dot(dir);
            if d > max {
                (best, max) = (i, d);
            }
        }
        best
    }

    /// `hillClimbing`.
    fn climb(&self, t: &Tables, dir: Vec3) -> usize {
        let mut index = usize::from(t.samples[nearest_offset(dir, usize::from(t.subdiv))]);
        let mut max = aos::dot(self.vertices[index], dir);
        let mut visited = [0u32; 8];
        loop {
            let from = index;
            let (count, at) = t.valencies[from];
            for &n in &t.adjacent[usize::from(at)..][..usize::from(count)] {
                let n = usize::from(n);
                let d = aos::dot(self.vertices[n], dir);
                if d > max && visited[n >> 5] & 1 << (n & 31) == 0 {
                    visited[n >> 5] |= 1 << (n & 31);
                    (max, index) = (d, n);
                }
            }
            if index == from {
                return index;
            }
        }
    }
}

/// `ComputeCubemapNearestOffset`.
fn nearest_offset(d: Vec3, subdiv: usize) -> usize {
    let (x, y, z) = (d.x.abs().to_bits(), d.y.abs().to_bits(), d.z.abs().to_bits());
    let (axis, major, u, v) = if y > x && y > z {
        (1, d.y, d.z, d.x)
    } else if z > x {
        (2, d.z, d.x, d.y)
    } else {
        (0, d.x, d.y, d.z)
    };
    let inv = 1.0 / major.abs();
    let half = 0.5 * (subdiv - 1) as f32;
    let cell = |c: f32| ((c * inv + 1.0) * half + 0.5) as usize; // as-ok: 0..subdiv, as PhysX's own cast
    let face = usize::from(major.is_sign_negative()) | axis << 1;
    face * (subdiv * subdiv) + cell(u) * subdiv + cell(v)
}

#[cfg(test)]
#[path = "cooked_tests.rs"]
mod tests;
