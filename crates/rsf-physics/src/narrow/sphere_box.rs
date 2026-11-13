//! PhysX 4.1's sphere swept against a box: `sweepCapsule_BoxGeom` (GuSweepTests.cpp) with the sphere
//! as a zero-length capsule, `gjkRaycastPenetration<CapsuleV, BoxV>` (gjk/GuGJKRaycast.h) in the
//! box's frame. SSE2 arithmetic (`aos`). Oracle: `physx_oracle` `bx` (UnityPlayer.so's own function).

use super::aos::{conjugate, dot, neg, normalize, normalize_safe, quat_rotate, quat_rotate_inv, quat_transform, scale};
use super::simplex::{Simplex, closest_point, do_simplex};
use crate::math::px_query::scene_clip;
use crate::math::{Quat, Vec3, physx, v3};

/// `BoxV::supportLocal`: `dir > 0 ? e : −e` per component.
fn box_support(e: Vec3, d: Vec3) -> Vec3 {
    let s = |d: f32, e: f32| if d > 0.0 { e } else { 0.0 - e };
    v3(s(d.x, e.x), s(d.y, e.y), s(d.z, e.z))
}

/// `gjkRaycast` with A = the sphere's centre `c` (margin = `radius`), B = the box at the origin
/// moving along `r`: `(lambda, normal, closestA)` in the box's frame.
fn gjk_raycast(c: Vec3, e: Vec3, r: Vec3, radius: f32) -> Option<(f32, Vec3, Vec3)> {
    let init = if dot(c, c) > f32::EPSILON { c } else { v3(1.0, 0.0, 0.0) };
    let isd = normalize(init);
    let (a0, b0) = (c, box_support(e, isd));
    let mut s = Simplex::new(a0 - b0, a0, b0);
    let mut lambda = 0.0f32;
    let mut x = Vec3::ZERO;
    let mut v = neg(s.q[0]);
    // CapsuleV's sweep margin is 0, so eps1 = 0 and the stop distance is the inflation alone.
    let ipe = 0.0 + radius;
    let inflation2 = ipe * ipe;
    let mut clos = s.q[0];
    let mut pre_clos = clos;
    let mut s_dist = dot(v, v);
    let mut not_terminated = s_dist > 0.0;
    let mut not_degenerated = true;
    let mut nor = v;
    // PhysX asserts size < 4 here: a full simplex ends the loop with sDist 0 first.
    while not_terminated && s.size < 4 {
        let mut min_dist = s_dist;
        pre_clos = clos;
        let vn = normalize(v);
        let nvn = neg(vn);
        let support_a = c;
        let mut support_b = x + box_support(e, nvn);
        let mut support = support_a - support_b;
        let vw = dot(vn, neg(support)) - ipe;
        if vw > 0.0 {
            let vr = dot(vn, r);
            if vr >= 0.0 {
                return None;
            }
            let old = lambda;
            lambda -= vw / vr;
            if lambda > old {
                if lambda > 1.0 {
                    return None;
                }
                let pre = x;
                x = scale(r, lambda) + Vec3::ZERO;
                s.shift(x - pre);
                support_b = x + box_support(e, nvn);
                support = support_a - support_b;
                min_dist = f32::MAX;
                nor = v;
            }
        }
        s.push(support, support_a, support_b);
        clos = do_simplex(&mut s, support);
        v = neg(clos);
        s_dist = dot(clos, clos);
        not_degenerated = min_dist > s_dist;
        not_terminated = s_dist > inflation2 && not_degenerated;
    }
    if !(s_dist > 0.0 && not_degenerated) {
        v = nor;
    }
    let nor = neg(normalize_safe(v, Vec3::ZERO));
    let closest = if not_degenerated { clos } else { pre_clos };
    let (ca, _) = closest_point(&s, closest);
    Some((lambda, nor, ca - scale(nor, radius)))
}

/// `sweepCapsule_BoxGeom` for a sphere at `center` swept along unit `dir` for `max` against the box
/// `(p, q, half)`: `(distance, point, normal)`; `None` for no hit or an initial overlap.
pub fn sweep_sphere_box(center: Vec3, radius: f32, dir: Vec3, max: f32, p: Vec3, q: Quat, half: Vec3) -> Option<(f32, Vec3, Vec3)> {
    let c = quat_rotate(conjugate(q), center - p);
    let r = quat_rotate_inv(q, neg(scale(dir, max)));
    let (toi, normal, closest_a) = gjk_raycast(c, half, r, radius)?;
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
