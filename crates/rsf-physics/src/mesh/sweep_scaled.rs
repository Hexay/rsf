//! The sphere sweep against a mesh whose `PxMeshScale` is not bitwise one (a `lossyScale` a few
//! ulps off counts): `sweepCapsule_MeshGeom_BV4`'s callback path, which takes every candidate
//! triangle to world space through `pose * scale` and sweeps there (`SweepCapsuleMeshHitCallback`,
//! `sweepSphereTriangle` in GuSweepsMesh.cpp).

use super::TriMesh;
use super::raycast::MeshHit;
use super::sweep::{SAME_DISTANCE, keep};
use super::sweep_tri::{closest_point_on_triangle, sphere_impact, sweep_sphere_vs_tri};
use crate::math::physx::{mat33_from_quat, quat_normalized};
use crate::math::{Quat, Vec3, v3};

/// `PxMat33(q) * scale.toMat33()`, the scale matrix diagonal (Unity's scale rotation is identity).
pub(crate) fn scaled_basis(r: [Vec3; 3], scale: Vec3) -> [Vec3; 3] {
    let diag = [v3(scale.x, 0.0, 0.0), v3(0.0, scale.y, 0.0), v3(0.0, 0.0, scale.z)];
    diag.map(|d| r[0] * d.x + r[1] * d.y + r[2] * d.z)
}

/// `squareDistance`: point to the segment `p0 + dir * [0, t]`.
fn square_distance(p0: Vec3, dir: Vec3, t: f32, point: Vec3) -> f32 {
    let mut diff = point - p0;
    let ft = diff.dot(dir).max(0.0).min(t);
    diff = diff - dir * ft;
    diff.length_squared()
}

/// `rejectTriangle` = `!coarseCullingTri || !cullTriangle`.
pub(crate) fn reject(center: Vec3, dir: Vec3, t: f32, radius: f32, tri: &[Vec3; 3], dpc0: f32) -> bool {
    let tri_center = (tri[0] + tri[1] + tri[2]) * (1.0 / 3.0);
    let d = square_distance(center, dir, t, tri_center).sqrt() - radius - 0.0001;
    let coarse = d < 0.0 || {
        let d = d * d;
        tri.iter().any(|&v| d <= (tri_center - v).length_squared())
    };
    if !coarse {
        return true;
    }
    let dp = [tri[0].dot(dir), tri[1].dot(dir), tri[2].dot(dir)];
    let r = radius + (0.001 + SAME_DISTANCE);
    dp[0].min(dp[1]).min(dp[2]) > dpc0 + t + r || dp.iter().all(|&x| x < dpc0 - r)
}

enum Swept {
    Miss,
    Overlap,
    Hit(f32, Vec3),
}

/// `::sweepSphereTriangle` on a world-space triangle, `max` = the callback's `minD`.
fn sweep_tri(tri: &[Vec3; 3], center: Vec3, radius: f32, dir: Vec3, max: f32) -> Swept {
    let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
    if n.dot(dir) > 0.0 {
        return Swept::Miss;
    }
    if (closest_point_on_triangle(center, tri[0], tri[1], tri[2]) - center).length_squared() <= radius * radius {
        return Swept::Overlap;
    }
    if reject(center, dir, max, radius, tri, center.dot(dir)) {
        return Swept::Miss;
    }
    let m = n.length();
    if m == 0.0 {
        return Swept::Miss;
    }
    let n = n * (1.0 / m);
    match sweep_sphere_vs_tri(tri, n, center, radius, dir) {
        Some(t) if keep(t, -n.dot(dir).abs(), max, 2.0, max) => Swept::Hit(t, n),
        _ => Swept::Miss,
    }
}

/// See the module doc; `None` for no hit or an initial overlap. Candidates go in index order (BV4
/// order differs only between exactly tied triangles).
#[allow(clippy::too_many_arguments)]
pub fn sweep_sphere_scaled(
    mesh: &TriMesh,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    center: Vec3,
    radius: f32,
    dir: Vec3,
    max: f32,
) -> Option<MeshHit> {
    let r = mat33_from_quat(quat_normalized(rotation));
    let m = scaled_basis(r, scale);
    // `PxMeshScale::hasNegativeDeterminant`: a mirrored mesh's triangles wind the other way.
    let flip = scale.x * scale.y * scale.z < 0.0;
    let to_world = |v: Vec3| m[0] * v.x + m[1] * v.y + m[2] * v.z + position;

    // Gather only: a rotation inverse and per-axis unscale, with slack for the near-unit scales.
    let rel = center - position;
    let local_o = v3(r[0].dot(rel) / scale.x, r[1].dot(rel) / scale.y, r[2].dot(rel) / scale.z);
    let local_d = v3(r[0].dot(dir) / scale.x, r[1].dot(dir) / scale.y, r[2].dot(dir) / scale.z);
    let slack = 1.0 / scale.x.abs().min(scale.y.abs()).min(scale.z.abs());
    let mut candidates = Vec::new();
    // `local_d` is unnormalised, so the ray parameter is the world distance; only the radius scales.
    mesh.bvh().ray(local_o, local_d, max * 1.001 + 0.01, radius * slack + 0.01, |i, _| {
        candidates.push(i);
        None
    });
    candidates.sort_unstable();

    let (mut hit_dist, mut best, mut best_align) = (max, max + SAME_DISTANCE, 2.0f32);
    let mut found: Option<MeshHit> = None;
    for i in candidates {
        let mut tri = mesh.triangle(i).map(to_world);
        if flip {
            tri.swap(1, 2);
        }
        let min_d = hit_dist + SAME_DISTANCE * 1.0f32.max(hit_dist);
        let (t, n) = match sweep_tri(&tri, center, radius, dir, min_d) {
            Swept::Miss => continue,
            Swept::Overlap => return None,
            Swept::Hit(t, n) => (t, n),
        };
        let align = -n.dot(dir).abs();
        if keep(t, align, best, best_align, max) {
            best_align = align;
            best = best.min(t);
            hit_dist = t;
            let (point, normal) = sphere_impact(center, dir, t, &tri);
            found = Some(MeshHit { distance: t, point, triangle: i, normal });
        }
    }
    found
}
