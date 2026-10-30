//! A `MeshCollider` at its pose: the convex hull's support map, and triangle candidates for
//! overlaps and sweeps (the raycast uses the PhysX-exact path in `mesh::raycast` instead).

use super::ShapeHit;
use crate::math::{Aabb, Quat, Vec3};
use crate::mesh::TriMesh;
use crate::narrow::cast::cast_convex;
use crate::narrow::gjk::{Support, distance};

/// A convex `MeshCollider`: PhysX cooks the hull from these vertices, so the support map of the
/// vertices is the hull's.
pub(super) struct Hull<'a> {
    pub mesh: &'a TriMesh,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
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

/// Front faces only, as PhysX sweeps a mesh without `eMESH_BOTH_SIDES`. port: Gu::sweepSphereTriangles
/// — a front face the sphere already touches is a distance-0 initial-overlap hit for the whole
/// mesh, which Unity's `SphereCast` drops: the mesh reports nothing, not its next triangle.
#[allow(clippy::too_many_arguments)]
pub(super) fn sweep_mesh(
    mesh: &TriMesh,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    radius: f32,
    origin: Vec3,
    dir: Vec3,
    max: f32,
) -> Option<ShapeHit> {
    if starts_touching(mesh, position, rotation, scale, radius, origin, dir) {
        return None;
    }
    let inv = inverse(scale);
    // An affine map keeps the ray parameter, so `t` means the same in both spaces.
    let local_o = rotation.rotate_inv(origin - position).mul_elem(inv);
    let local_d = rotation.rotate_inv(dir).mul_elem(inv);
    let inflate = radius * inv.abs().max_element();
    let mut best: Option<ShapeHit> = None;
    mesh.bvh().ray(local_o, local_d, max, inflate, |i, reach| {
        let tri = world_triangle(mesh, i, position, rotation, scale);
        let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
        if n.dot(dir) >= 0.0 {
            return None;
        }
        let (t, normal) = cast_convex(&tri, radius, origin, dir, reach)?;
        if best.is_none_or(|b| t < b.t) {
            best = Some(ShapeHit {
                t,
                point: origin + dir * t - normal * radius,
                normal,
                feature: i,
            });
            return Some(t);
        }
        None
    });
    best
}

/// Whether a sphere at `origin` touches a triangle facing against `dir` (culling first, as PhysX
/// tests initial overlap only on the triangles it keeps).
fn starts_touching(mesh: &TriMesh, position: Vec3, rotation: Quat, scale: Vec3, radius: f32, origin: Vec3, dir: Vec3) -> bool {
    let r = Vec3 { x: radius, y: radius, z: radius };
    let start = Aabb::of_points([origin - r, origin + r]);
    let mut touching = false;
    mesh_candidates(mesh, position, rotation, scale, &start, |tri| {
        if touching || (tri[1] - tri[0]).cross(tri[2] - tri[0]).dot(dir) > 0.0 {
            return;
        }
        touching = distance(&origin, &tri).0 <= radius;
    });
    touching
}
