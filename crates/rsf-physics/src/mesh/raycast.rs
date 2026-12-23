//! `raycast_triangleMesh` as PhysX 4.1 (BV4 midphase) performs it for a static `MeshCollider`:
//! bit-exact on every captured object (rust-seed-reversal NATIVE-READING.md, "PhysX raycast
//! investigation log"; `tests/golden_raycast.rs` here).
//!
//! Provenance: `skew_full_in` from rust-seed-reversal `worldgen/src/unity/physx/raycast.rs`, with
//! the brute-force triangle loop replaced by a BVH walk. The walk keeps the brute force's answer by
//! breaking distance ties on the lower triangle ordinal, which is what ascending iteration did.

use super::TriMesh;
use super::triangle::{impact, intersect_ray_triangle_both, intersect_ray_triangle_enlarged};
use crate::math::physx::{mat33_from_quat, quat_normalized_seq, rotate, rotate_inv};
use crate::math::{Quat, Vec3, quat, v3};

/// `PxRaycastHit` as `Collider.Raycast` reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshHit {
    pub distance: f32,
    pub point: Vec3,
    pub triangle: u32,
    /// World-space face normal (`BV4_RaycastSingle`'s; a scaled mesh's through `processLocalNormal`).
    pub normal: Vec3,
}

/// The nearest front-facing hit strictly within `max_distance`.
///
/// `rotation` is the actor's `Transform.rotation` (PhysX normalises it, as `setGlobalPose` does),
/// `scale` the `PxMeshScale` Unity handed it — `lossyScale` when the collider was created. A bitwise
/// unit scale takes BV4's identity path, which has no `1e-3` reach tolerance.
pub fn raycast_physx(
    mesh: &TriMesh,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Option<MeshHit> {
    raycast_physx_sided(mesh, position, rotation, scale, origin, direction, max_distance, false)
}

/// [`raycast_physx`]; `backfaces` (`Physics.queriesHitBackfaces`: `eMESH_BOTH_SIDES`) also hits
/// back faces, reporting the face's own normal (pointing along the ray).
#[allow(clippy::too_many_arguments)]
pub fn raycast_physx_sided(
    mesh: &TriMesh,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
    backfaces: bool,
) -> Option<MeshHit> {
    let q = quat_normalized_seq(rotation);
    let p = position;
    let identity = scale == Vec3::ONE;
    let columns = mat33_from_quat(q);
    let dot3 = |c: Vec3, v: Vec3| (c.x * v.x + c.y * v.y) + c.z * v.z;

    let (local_origin, local_direction, max_local, dist_coeff) = if identity {
        // `setupWorldMatrix` + `inverseTransform`: two dots subtracted per axis, not a rotation of `origin - p`.
        let [c0, c1, c2] = columns;
        let local = |c: Vec3| dot3(c, origin) - dot3(c, p);
        (
            v3(local(c0), local(c1), local(c2)),
            v3(
                dot3(c0, direction),
                dot3(c1, direction),
                dot3(c2, direction),
            ),
            max_distance,
            None,
        )
    } else {
        // `world2vertexSkew = scale.getInverse() * pose.getInverse()`: the analytic inverse.
        let inv_s = v3(1.0 / scale.x, 1.0 / scale.y, 1.0 / scale.z);
        let [m0, m1, m2] = mat33_from_quat(quat(-q.x, -q.y, -q.z, q.w)).map(|c| inv_s.mul_elem(c));
        let m33 = |v: Vec3| {
            v3(
                (m0.x * v.x + m1.x * v.y) + m2.x * v.z,
                (m0.y * v.x + m1.y * v.y) + m2.y * v.z,
                (m0.z * v.x + m1.z * v.y) + m2.z * v.z,
            )
        };
        let mt = inv_s.mul_elem(rotate_inv(q, -p));
        let o = m33(origin);
        let d = m33(direction);
        // `PxVec3::normalize` scales by a reciprocal.
        let magnitude = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
        if magnitude <= 0.0 {
            return None;
        }
        let f = 1.0f32 / magnitude;
        (
            o + mt,
            d * f,
            max_distance * magnitude + 1e-3,
            Some(1.0f32 / magnitude),
        )
    };

    let enlarge = mesh.geom_epsilon;
    let mut best: Option<(f32, Vec3, u32)> = None;
    mesh.bvh().ray(
        local_origin,
        local_direction,
        max_local,
        0.0,
        |ordinal, _| {
            let abc = mesh.triangle(ordinal);
            let (t, u, v) = if backfaces {
                intersect_ray_triangle_both(local_origin, local_direction, abc, enlarge)?
            } else {
                intersect_ray_triangle_enlarged(local_origin, local_direction, abc, enlarge)?
            };
            // BV4's leaf test `t < best`, seeded with the reach; ties go to the lower ordinal.
            let better = best.is_none_or(|(prev, _, prev_ordinal)| {
                t < prev || (t == prev && ordinal < prev_ordinal)
            });
            if t >= 0.0 && t < max_local && better {
                best = Some((t, impact(u, v, abc), ordinal));
                return Some(t);
            }
            None
        },
    );

    // A closest hit at exactly 0 (origin on a face) is no hit at all, not a skip to the next face.
    let (t, local_point, triangle) = best.filter(|(t, ..)| *t != 0.0)?;
    let point = if identity {
        // `multiply3x3V_Aligned(LocalPt, world) + column3` — the matrix's columns, not `q.rotate`.
        let [c0, c1, c2] = columns;
        let row = |a: f32, b: f32, c: f32, o: f32| {
            ((a * local_point.x + b * local_point.y) + c * local_point.z) + o
        };
        v3(
            row(c0.x, c1.x, c2.x, p.x),
            row(c0.y, c1.y, c2.y, p.y),
            row(c0.z, c1.z, c2.z, p.z),
        )
    } else {
        rotate(q, local_point.mul_elem(scale)) + p
    };
    let [a, b, c] = mesh.triangle(triangle);
    let (e1, e2) = (a - b, a - c);
    let mut local = v3(e1.y * e2.z - e1.z * e2.y, e1.z * e2.x - e1.x * e2.z, e1.x * e2.y - e1.y * e2.x);
    let mut normal = if identity {
        let [c0, c1, c2] = columns;
        let row = |x: f32, y: f32, z: f32| (x * local.x + y * local.y) + z * local.z;
        v3(row(c0.x, c1.x, c2.x), row(c0.y, c1.y, c2.y), row(c0.z, c1.z, c2.z))
    } else {
        // `processLocalNormal`: the local normal, already normalized, through `world2vertexSkew.rotateTranspose`
        super::sweep_tri::normalize(&mut local);
        let inv_s = v3(1.0 / scale.x, 1.0 / scale.y, 1.0 / scale.z);
        let [m0, m1, m2] = mat33_from_quat(quat(-q.x, -q.y, -q.z, q.w)).map(|m| inv_s.mul_elem(m));
        v3(dot3(m0, local), dot3(m1, local), dot3(m2, local))
    };
    super::sweep_tri::normalize(&mut normal);
    Some(MeshHit {
        distance: dist_coeff.map_or(t, |c| t * c),
        point,
        triangle,
        normal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floor_at(y: f32) -> TriMesh {
        TriMesh::new(
            vec![v3(0.0, y, 0.0), v3(0.0, y, 1.0), v3(1.0, y, 0.0)],
            &[0, 1, 2],
        )
        .unwrap_or_else(|| panic!("mesh"))
    }

    fn cast_down(max: f32, scale: Vec3) -> Option<f32> {
        let floor = floor_at(-5.0005);
        raycast_physx(
            &floor,
            Vec3::ZERO,
            Quat::IDENTITY,
            scale,
            v3(0.25, 0.0, 0.25),
            v3(0.0, -1.0, 0.0),
            max,
        )
        .map(|h| h.point.y)
    }

    fn nudge(value: f32, n: i32) -> f32 {
        f32::from_bits((value.to_bits() as i32 + n) as u32)
    }

    /// The unit-scale path accepts strictly inside `maxDistance`, with no tolerance.
    #[test]
    fn a_unit_scale_cast_ends_strictly_at_max_distance() {
        assert_eq!(cast_down(nudge(5.0005, 1), Vec3::ONE), Some(-5.0005));
        assert_eq!(
            cast_down(5.0005, Vec3::ONE),
            None,
            "a hit exactly at the end is a miss"
        );
        assert_eq!(cast_down(5.0, Vec3::ONE), None);
    }

    /// One ulp of scale leaves `isIdentity()`, and the skew path's reach gains `1e-3`.
    #[test]
    fn a_scaled_cast_reaches_1e_3_past_max_distance() {
        let off = v3(nudge(1.0, 1), 1.0, 1.0);
        assert_eq!(
            cast_down(5.0, off).map(|y| (y + 5.0005).abs() < 1e-5),
            Some(true)
        );
        assert_eq!(
            cast_down(4.998, off),
            None,
            "2.5e-3 past the end is still a miss"
        );
    }

    #[test]
    fn a_rotated_scaled_mesh_reports_a_world_normal() {
        let floor = floor_at(0.0);
        let hit = raycast_physx(
            &floor,
            v3(10.0, 1.0, 0.0),
            Quat::IDENTITY,
            v3(2.0, 2.0, 2.0),
            v3(10.5, 5.0, 0.5),
            v3(0.0, -1.0, 0.0),
            10.0,
        );
        let hit = hit.unwrap_or_else(|| panic!("no hit"));
        assert!(
            (hit.distance - 4.0).abs() < 1e-5 && (hit.normal.y - 1.0).abs() < 1e-6,
            "{hit:?}"
        );
    }
}
