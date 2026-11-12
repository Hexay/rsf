//! A sphere swept against a static `MeshCollider` as PhysX 4.1's `sweepCapsule_MeshGeom_BV4` runs
//! it for `Physics.SphereCast`. At unit scale: the sphere taken into mesh space through
//! `setupWorldMatrix`, `triSphereSweep` per triangle with `keepTriangle`'s choice, the impact
//! computed in world space from the chosen triangle (`computeImpactDataT`). Any other scale:
//! `sweep_scaled`. See docs/physics/PHYSICS.md § Sphere sweeps.

use super::TriMesh;
use super::raycast::MeshHit;
use super::sweep_scaled::{scaled_basis, sweep_sphere_scaled};
use super::sweep_tri::{normalize, sphere_impact, sweep_sphere_vs_tri};
use crate::math::physx::{mat33_from_quat, mat33_padded, quat_normalized};
use crate::math::px_query::{center_extents, scene_clip};
use crate::math::{Quat, Vec3, v3};

/// `GU_EPSILON_SAME_DISTANCE`.
pub(super) const SAME_DISTANCE: f32 = 1e-3;

/// `keepTriangle`.
pub(crate) fn keep(dist: f32, align: f32, best: f32, best_align: f32, max: f32) -> bool {
    if dist > max {
        return false;
    }
    let eps = SAME_DISTANCE * 1.0f32.max(dist.max(best));
    dist < best - eps
        || (dist < best + eps && align < best_align)
        || (align == best_align && dist < best)
        || dist == 0.0
}

/// `Gu::computeBounds` of the mesh shape (`transformNoEmptyTestV` of the cooked local bounds):
/// world `(min, max)`.
pub(super) fn world_bounds(mesh: &TriMesh, position: Vec3, rotation: Quat, scale: Vec3) -> (Vec3, Vec3) {
    let r = mat33_padded(quat_normalized(rotation));
    let m = if scale.x.to_bits() == 1f32.to_bits() && scale.y.to_bits() == 1f32.to_bits() && scale.z.to_bits() == 1f32.to_bits() {
        r
    } else {
        scaled_basis(r, scale)
    };
    let b = mesh.local_bounds();
    let (c, e) = center_extents(b.min, b.max);
    let center = m[0] * c.x + m[1] * c.y + m[2] * c.z + position;
    let abs = |v: Vec3| v3(v.x.abs(), v.y.abs(), v.z.abs());
    let ext = abs(m[0] * e.x) + abs(m[1] * e.y) + abs(m[2] * e.z);
    (center - ext, center + ext)
}

/// `PxScene::sweep` of a sphere with this mesh as the shape: the scene layer's clip and offset
/// (`math::px_query`) around `sweep_sphere_physx`.
#[allow(clippy::too_many_arguments)]
pub fn sweep_sphere_scene(
    mesh: &TriMesh,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    center: Vec3,
    radius: f32,
    dir: Vec3,
    max: f32,
) -> Option<MeshHit> {
    let clip = scene_clip(center, radius, dir, max, world_bounds(mesh, position, rotation, scale))?;
    let mut h = sweep_sphere_physx(mesh, position - clip.shift, rotation, scale, center, radius, dir, clip.distance)?;
    h.distance += clip.offset;
    h.point = h.point + clip.shift;
    Some(h)
}

/// The front-face hit of a sphere at `center` swept along unit `dir` up to `max`; `None` for no
/// hit or one already touching at the start (Unity's SphereCast reports neither). `scale` is the
/// `PxMeshScale`.
#[allow(clippy::too_many_arguments)]
pub fn sweep_sphere_physx(
    mesh: &TriMesh,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    center: Vec3,
    radius: f32,
    dir: Vec3,
    max: f32,
) -> Option<MeshHit> {
    if scale != Vec3::ONE {
        return sweep_sphere_scaled(mesh, position, rotation, scale, center, radius, dir, max);
    }
    let q = quat_normalized(rotation);
    let identity_rot = q.x.to_bits() == 0 && q.y.to_bits() == 0 && q.z.to_bits() == 0 && q.w.to_bits() == 1f32.to_bits();
    let zero_pos = position.x.to_bits() == 0 && position.y.to_bits() == 0 && position.z.to_bits() == 0;
    let world = (!identity_rot || !zero_pos).then(|| {
        let columns = if identity_rot { [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)] } else { mat33_from_quat(q) };
        (columns, position)
    });
    let dot3 = |c: Vec3, v: Vec3| (c.x * v.x + c.y * v.y) + c.z * v.z;
    let (local_o, local_d) = match world {
        Some(([c0, c1, c2], p)) => {
            let local = |c: Vec3| dot3(c, center) - dot3(c, p);
            (v3(local(c0), local(c1), local(c2)), v3(dot3(c0, dir), dot3(c1, dir), dot3(c2, dir)))
        }
        None => (center, dir),
    };

    // `triSphereSweep`: (best, best alignment, kept (distance, triangle)).
    let mut state = (f32::MAX, 2.0f32, None);
    let mut test = |tri: [Vec3; 3], i: u32, stabbed_out: &mut f32| {
        let (best, best_align, stabbed) = &mut state;
        let mut normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
        if normal.dot(local_d) > 0.0 {
            return false;
        }
        normalize(&mut normal);
        let Some(dist) = sweep_sphere_vs_tri(&tri, normal, local_o, radius, local_d) else { return false };
        let align = -normal.dot(local_d).abs();
        if keep(dist, align, *best, *best_align, max) {
            *stabbed = Some((dist, tri, i));
            *stabbed_out = dist;
            *best = best.min(dist);
            *best_align = align;
        }
        false
    };
    match mesh.bv4() {
        Some(b) => b.sweep(local_o, local_d, v3(radius, radius, radius), max, |i, s| test(b.triangle(i), b.remap[i as usize], s)),
        None => {
            let mut candidates = Vec::new();
            mesh.bvh().ray(local_o, local_d, max, radius, |i, _| {
                candidates.push(i);
                None
            });
            candidates.sort_unstable();
            let mut unused = max;
            for i in candidates {
                test(mesh.triangle(i), i, &mut unused);
            }
        }
    }

    let (t, tri, triangle) = state.2.filter(|&(t, _, _)| t != 0.0)?;
    let tri = tri.map(|v| match world {
        // `PxMat44::transform`: the columns scaled and summed, then the translation.
        Some(([c0, c1, c2], p)) => c0 * v.x + c1 * v.y + c2 * v.z + p,
        None => v,
    });
    let (point, normal) = sphere_impact(center, dir, t, &tri);
    Some(MeshHit { distance: t, point, triangle, normal })
}
