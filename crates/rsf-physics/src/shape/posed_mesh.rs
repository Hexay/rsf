//! A `MeshCollider` at its pose: the convex hull's support map, and triangle candidates for
//! overlaps (raycasts and sphere sweeps use the PhysX-exact paths in `mesh`).

use super::Geom;
use crate::math::{Aabb, Quat, Vec3};
use crate::mesh::TriMesh;
use crate::mesh::convex_query::PlacedHull;
use crate::narrow::cast::cast_convex;
use crate::narrow::gjk::Support;

impl Geom {
    /// A convex mesh whose cooked hull the library has: PhysX's own queries answer for it.
    pub(super) fn cooked_hull(&self) -> Option<PlacedHull<'_>> {
        let Geom::Mesh { mesh, position, rotation, scale, convex: true } = self else { return None };
        Some(PlacedHull::new(mesh.cooked()?, *position, *rotation, *scale))
    }
}

/// A convex `MeshCollider` without one: the hull of its own vertices.
pub(super) struct Hull<'a> {
    pub mesh: &'a TriMesh,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Hull<'_> {
    /// `(t, normal)` of a swept sphere, about the hull's own position: world coordinates are too coarse for
    /// `cast_convex`'s tolerance.
    pub(super) fn sweep_sphere(&self, radius: f32, origin: Vec3, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        cast_convex(&Hull { position: Vec3::ZERO, ..*self }, radius, origin - self.position, dir, max)
    }
}

impl Support for Hull<'_> {
    fn support(&self, d: Vec3) -> Vec3 {
        let local = self.rotation.rotate_inv(d).mul_elem(self.scale);
        let verts = self.mesh.vertices();
        let mut best = verts[0];
        let mut best_dot = best.dot(local);
        for &v in &verts[1..] {
            let k = v.dot(local);
            if k > best_dot {
                (best, best_dot) = (v, k);
            }
        }
        self.rotation.rotate(best.mul_elem(self.scale)) + self.position
    }
    fn any_point(&self) -> Vec3 {
        self.rotation
            .rotate(self.mesh.vertices()[0].mul_elem(self.scale))
            + self.position
    }
}

fn inverse(scale: Vec3) -> Vec3 {
    Vec3 {
        x: 1.0 / scale.x,
        y: 1.0 / scale.y,
        z: 1.0 / scale.z,
    }
}

fn world_triangle(
    mesh: &TriMesh,
    i: u32,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
) -> [Vec3; 3] {
    mesh.triangle(i)
        .map(|v| rotation.rotate(v.mul_elem(scale)) + position)
}

/// Triangles (world space) whose local boxes meet the world box `query`.
pub(super) fn mesh_candidates(
    mesh: &TriMesh,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    query: &Aabb,
    mut visit: impl FnMut([Vec3; 3]),
) {
    let inv = inverse(scale);
    let local = Aabb::of_points((0..8).map(|i| {
        let c = Vec3 {
            x: if i & 1 == 0 { query.min.x } else { query.max.x },
            y: if i & 2 == 0 { query.min.y } else { query.max.y },
            z: if i & 4 == 0 { query.min.z } else { query.max.z },
        };
        rotation.rotate_inv(c - position).mul_elem(inv)
    }));
    mesh.bvh().query(&local, |i| {
        visit(world_triangle(mesh, i, position, rotation, scale))
    });
}
