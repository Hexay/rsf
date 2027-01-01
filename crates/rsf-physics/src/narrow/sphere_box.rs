//! PhysX 4.1's sphere swept against a box: `sweepCapsule_BoxGeom` (GuSweepTests.cpp) with the sphere
//! as a zero-length capsule, `gjkRaycastPenetration<CapsuleV, BoxV>` (`px_gjk`) in the
//! box's frame. SSE2 arithmetic (`aos`). Oracle: `physx_oracle` `bx` (UnityPlayer.so's own function).

use super::aos::{conjugate, neg, quat_rotate, quat_rotate_inv, quat_transform, scale};
use super::px_gjk::{BoxV, CapsuleV, raycast};
use crate::math::px_query::scene_clip;
use crate::math::{Quat, Vec3, physx};

/// `sweepCapsule_BoxGeom` for a sphere at `center` swept along unit `dir` for `max` against the box
/// `(p, q, half)`: `(distance, point, normal)`; `None` for no hit or an initial overlap.
pub fn sweep_sphere_box(center: Vec3, radius: f32, dir: Vec3, max: f32, p: Vec3, q: Quat, half: Vec3) -> Option<(f32, Vec3, Vec3)> {
    let c = quat_rotate(conjugate(q), center - p);
    let r = quat_rotate_inv(q, neg(scale(dir, max)));
    let (toi, normal, closest_a) = raycast(&CapsuleV { p0: c, p1: c, radius }, &BoxV(half), c, r, radius)?;
    if 0.0 >= toi {
        return None;
    }
    let length = max * toi;
    let point = scale(dir, length) + quat_transform(q, p, closest_a);
    Some((length, point, quat_rotate(q, normal)))
}

/// `sweep_sphere_box` as `PxScene::sweep` runs it: `Gu::computeBounds`' box extents clip the sweep,
/// a far start moves the box back (PHYSICS.md § Sphere sweeps).
pub(crate) fn sweep_sphere_box_scene(center: Vec3, radius: f32, dir: Vec3, max: f32, p: Vec3, q: Quat, half: Vec3) -> Option<(f32, Vec3, Vec3)> {
    let [c0, c1, c2] = physx::mat33_padded(q);
    let ext = (scale(c0, half.x).abs() + scale(c1, half.y).abs()) + scale(c2, half.z).abs();
    let clip = scene_clip(center, radius, dir, max, (p - ext, p + ext))?;
    let (t, point, normal) = sweep_sphere_box(center, radius, dir, clip.distance, p - clip.shift, q, half)?;
    Some((t + clip.offset, point + clip.shift, normal))
}
