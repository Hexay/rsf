//! `Gu::intersectRayTriangle` with culling, as PhysX 4.1 spells it.
//!
//! Provenance: copied from rust-seed-reversal `worldgen/src/unity/physx/raycast/triangle.rs`.

use crate::math::Vec3;

/// `GU_CULLING_EPSILON_RAY_TRIANGLE` — `FLT_EPSILON²`.
const CULLING_EPSILON: f32 = f32::EPSILON * f32::EPSILON;

/// `(t, u, v)` of a front-facing hit. `enlarge` widens the u/v limits by `enlarge*det`, as BV4's
/// `RayTriOverlapT` does with the mesh's `geomEpsilon`.
pub(crate) fn intersect_ray_triangle_enlarged(
    origin: Vec3,
    dir: Vec3,
    abc: [Vec3; 3],
    enlarge: f32,
) -> Option<(f32, f32, f32)> {
    let [v0, v1, v2] = abc;
    let edge1 = v1 - v0;
    let edge2 = v2 - v0;
    let pvec = dir.cross(edge2);
    let det = edge1.dot(pvec);
    if det < CULLING_EPSILON {
        return None;
    }
    let coeff = enlarge * det;
    let (lo, hi) = (-coeff, det + coeff);
    let tvec = origin - v0;
    let u = tvec.dot(pvec);
    if u < lo || u > hi {
        return None;
    }
    let qvec = tvec.cross(edge1);
    let v = dir.dot(qvec);
    if v < lo || (u + v) > hi {
        return None;
    }
    let t = edge2.dot(qvec);
    let inv_det = 1.0f32 / det;
    Some((t * inv_det, u * inv_det, v * inv_det))
}

/// `(t, u, v)` of a hit on either side (`intersectRayTriangle<false>`, `eMESH_BOTH_SIDES`): the
/// u/v limits are tested after scaling by `1/det`.
pub(crate) fn intersect_ray_triangle_both(origin: Vec3, dir: Vec3, abc: [Vec3; 3], enlarge: f32) -> Option<(f32, f32, f32)> {
    let [v0, v1, v2] = abc;
    let edge1 = v1 - v0;
    let edge2 = v2 - v0;
    let pvec = dir.cross(edge2);
    let det = edge1.dot(pvec);
    if det.abs() < CULLING_EPSILON {
        return None;
    }
    let inv_det = 1.0f32 / det;
    let tvec = origin - v0;
    let u = tvec.dot(pvec) * inv_det;
    if u < -enlarge || u > 1.0 + enlarge {
        return None;
    }
    let qvec = tvec.cross(edge1);
    let v = dir.dot(qvec) * inv_det;
    if v < -enlarge || (u + v) > 1.0 + enlarge {
        return None;
    }
    Some((edge2.dot(qvec) * inv_det, u, v))
}

#[cfg(test)]
fn intersect_ray_triangle(
    origin: Vec3,
    dir: Vec3,
    abc: [Vec3; 3],
) -> Option<(f32, f32, f32)> {
    intersect_ray_triangle_enlarged(origin, dir, abc, 0.0)
}

/// BV4's impact point: `p0` is added LAST, not the `(1-u-v)*p0 + u*p1 + v*p2` its comment quotes.
pub(crate) fn impact(u: f32, v: f32, abc: [Vec3; 3]) -> Vec3 {
    let w = 1.0f32 - u - v;
    Vec3 {
        x: u * abc[1].x + v * abc[2].x + w * abc[0].x,
        y: u * abc[1].y + v * abc[2].y + w * abc[0].y,
        z: u * abc[1].z + v * abc[2].z + w * abc[0].z,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    const FLOOR: [Vec3; 3] = [v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)];

    #[test]
    fn a_down_ray_hits_an_up_facing_triangle() {
        let (t, ..) = intersect_ray_triangle(v3(0.25, 2.0, 0.25), v3(0.0, -1.0, 0.0), FLOOR)
            .unwrap_or_default();
        assert_eq!(t, 2.0);
    }

    #[test]
    fn the_back_face_is_culled() {
        assert!(intersect_ray_triangle(v3(0.25, -2.0, 0.25), v3(0.0, 1.0, 0.0), FLOOR).is_none());
    }

    #[test]
    fn both_sides_hits_the_back_face() {
        let (t, ..) = intersect_ray_triangle_both(v3(0.25, -2.0, 0.25), v3(0.0, 1.0, 0.0), FLOOR, 0.0).unwrap_or_default();
        assert_eq!(t, 2.0);
    }

    #[test]
    fn enlarge_accepts_a_graze_just_past_the_edge() {
        let o = v3(-1e-7, 2.0, 0.25);
        assert!(intersect_ray_triangle(o, v3(0.0, -1.0, 0.0), FLOOR).is_none());
        assert!(intersect_ray_triangle_enlarged(o, v3(0.0, -1.0, 0.0), FLOOR, 1e-6).is_some());
    }
}
