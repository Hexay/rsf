//! A box swept against one convex core or one triangle. Triangles take PhysX 4.1's SAT test
//! (`GuSweepBoxTriangle_SAT.h`, what BV4's `triBoxSweep` runs for `Physics.BoxCast`); convex cores
//! (boxes, spheres, capsules, hulls, heightfield triangles: PhysX's `gjkRaycastPenetration`) take
//! GJK conservative advancement, equal to ~1e-5 m, not bit-exact.

use super::gjk::{Obb, Support, distance};
use crate::math::Vec3;

/// One shape's sweep result. PhysX reports an initial overlap as a distance-0 hit, which Unity
/// then drops: the caller must not fall back to a later contact of the same collider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Swept {
    Miss,
    Overlap,
    /// `(t, outward normal of the shape, contact point on the shape)`.
    Hit(f32, Vec3, Vec3),
}

/// `obb` swept along unit `dir` up to `max` against `shape` inflated by `margin`.
pub(crate) fn cast_box_convex(obb: &Obb, dir: Vec3, max: f32, shape: &(impl Support + ?Sized), margin: f32) -> Swept {
    cast_swept(|by| Obb { center: obb.center + by, ..*obb }, dir, max, shape, margin)
}

/// [`cast_box_convex`] for any convex core, `moved` by a way.
pub(crate) fn cast_swept<S: Support>(moved: impl Fn(Vec3) -> S, dir: Vec3, max: f32, shape: &(impl Support + ?Sized), margin: f32) -> Swept {
    const TOLERANCE: f32 = 1e-5;
    let mut t = 0.0f32;
    for _ in 0..64 {
        let (d, on_box, on_shape) = distance(&moved(dir * t), shape);
        if d <= margin + TOLERANCE {
            if t == 0.0 {
                return Swept::Overlap;
            }
            let n = if d > 0.0 { (on_box - on_shape) * (1.0 / d) } else { -dir };
            return Swept::Hit(t, n, on_shape + n * margin);
        }
        let n = (on_shape - on_box) * (1.0 / d);
        let closing = dir.dot(n);
        if closing <= 1e-7 {
            return Swept::Miss;
        }
        t += (d - margin) / closing;
        if t > max {
            return Swept::Miss;
        }
    }
    Swept::Miss
}

fn at(v: Vec3, i: usize) -> f32 {
    [v.x, v.y, v.z][i]
}

/// `testSeparationAxes`' running state: `bValidMTD`, `tfirst`, `tlast`.
struct Span {
    valid_mtd: bool,
    first: f32,
    last: f32,
}

/// `testAxis` / `testAxisXYZ`: narrows `[first, last]`; false when the axis separates for good.
fn test_axis(tri: &[Vec3; 3], extents: Vec3, dir: Vec3, axis: Vec3, one_over: Option<f32>, s: &mut Span) -> bool {
    let (d0t, d1t, d2t, box_ext, v) = match one_over {
        None => (
            tri[0].dot(axis),
            tri[1].dot(axis),
            tri[2].dot(axis),
            axis.x.abs() * extents.x + axis.y.abs() * extents.y + axis.z.abs() * extents.z,
            dir.dot(axis),
        ),
        Some(_) => {
            let i = if axis.x != 0.0 { 0 } else if axis.y != 0.0 { 1 } else { 2 };
            (at(tri[0], i), at(tri[1], i), at(tri[2], i), at(extents, i), at(dir, i))
        }
    };
    let tri_min = d0t.min(d1t).min(d2t);
    let tri_max = d0t.max(d1t).max(d2t);
    let d0 = -box_ext - tri_max;
    let d1 = box_ext - tri_min;
    let intersect = d0 <= 0.0 && d1 >= 0.0;
    s.valid_mtd &= intersect;
    if v.abs() < 1.0e-6 {
        return intersect;
    }
    let one_over_v = match one_over {
        None => -1.0 / v,
        Some(o) => -o,
    };
    let (a, b) = (d0 * one_over_v, d1 * one_over_v);
    let (t0, t1) = (a.min(b), a.max(b));
    if t0 > s.last || t1 < s.first {
        return false;
    }
    s.last = t1.min(s.last);
    s.first = t0.max(s.first);
    true
}

const X: Vec3 = Vec3 { x: 1.0, y: 0.0, z: 0.0 };
const Y: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
const Z: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0 };

/// PhysX `Gu::triBoxSweepTestBoxSpace_inlined`: `tri` in box space (box centred, axis-aligned),
/// `dir` the whole motion, `t` in `[0, tmax]` as a fraction of it; `Some(0)` = initial overlap.
pub(crate) fn tri_box_sweep_sat(tri: &[Vec3; 3], extents: Vec3, dir: Vec3, one_over_dir: Vec3, tmax: f32, backface_culling: bool) -> Option<f32> {
    let normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
    // ">=" is PhysX's ("is important").
    if backface_culling && normal.dot(dir) >= 0.0 {
        return None;
    }
    let mut s = Span { valid_mtd: true, first: -f32::MAX, last: f32::MAX };
    let mut axis = |a: Vec3, o: Option<f32>| test_axis(tri, extents, dir, a, o, &mut s);
    if !axis(normal, None) || !axis(X, Some(one_over_dir.x)) || !axis(Y, Some(one_over_dir.y)) || !axis(Z, Some(one_over_dir.z)) {
        return None;
    }
    for i in 0..3 {
        let e = tri[(i + 1) % 3] - tri[i];
        // Ps::cross100 / cross010 / cross001.
        for sep in [Vec3 { x: 0.0, y: -e.z, z: e.y }, Vec3 { x: e.z, y: 0.0, z: -e.x }, Vec3 { x: -e.y, y: e.x, z: 0.0 }] {
            if sep.dot(sep) >= 1.0e-6 && !axis(sep, None) {
                return None;
            }
        }
    }
    if s.first > tmax || s.last < 0.0 {
        return None;
    }
    if s.first <= 0.0 {
        return s.valid_mtd.then_some(0.0);
    }
    Some(s.first)
}

#[cfg(test)]
#[path = "box_cast_tests.rs"]
mod tests;
