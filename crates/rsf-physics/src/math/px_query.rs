//! PhysX 4.1.2's scene-query layer around a shape sweep (`GeomQueryAny::geomHit`,
//! NpSceneQueries.cpp): every shape's sweep is clipped to the combined bounds of the query
//! sphere and the shape, and a far start is moved up by shifting the shape toward it.

use super::{Vec3, v3};

/// `PX_MAX_SWEEP_DISTANCE`.
const MAX_SWEEP_DISTANCE: f32 = 1e8;
/// `SQ_PRUNER_INFLATION`.
const PRUNER_INFLATION: f32 = 1.01;
/// `GU_RAY_SURFACE_OFFSET`.
const SURFACE_OFFSET: f32 = 10.0;

/// `selectMax` / `selectMin` (`PxMax` / `PxMin` on floats): `a > b ? a : b`.
pub(crate) fn px_max(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

pub(crate) fn px_min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

fn px_sign(a: f32) -> f32 {
    if a >= 0.0 { 1.0 } else { -1.0 }
}

/// `Gu::intersectRayAABB2` (scalar, with `RAYAABB_EPSILON`): `(tnear < tfar, tnear, tfar)`.
pub(crate) fn ray_aabb2(min: Vec3, max: Vec3, ro: Vec3, rd: Vec3, max_dist: f32) -> (bool, f32, f32) {
    const EPS: f32 = 0.00001;
    let slab = |lo: f32, hi: f32, o: f32, d: f32| {
        let inv = 1.0 / (px_max(d.abs(), 1e-9) * px_sign(d));
        let (t0, t1) = ((lo - EPS - o) * inv, (hi + EPS - o) * inv);
        (px_min(t0, t1), px_max(t0, t1))
    };
    let (x0, x1) = slab(min.x, max.x, ro.x, rd.x);
    let (y0, y1) = slab(min.y, max.y, ro.y, rd.y);
    let (z0, z1) = slab(min.z, max.z, ro.z, rd.z);
    let tnear = px_max(px_max(px_max(x0, y0), z0), 0.0);
    let tfar = px_min(px_min(px_min(x1, y1), z1), max_dist);
    (tnear < tfar, tnear, tfar)
}

/// `PxBounds3::getCenter` / `getExtents`.
pub(crate) fn center_extents(min: Vec3, max: Vec3) -> (Vec3, Vec3) {
    ((min + max) * 0.5, (max - min) * 0.5)
}

pub(crate) fn splat(s: f32) -> Vec3 {
    v3(s, s, s)
}

/// One shape's sweep as the scene runs it: the shape moved by `-shift`, swept `distance`; add
/// `offset` to the hit distance and `shift` to the hit point.
pub(crate) struct Clip {
    pub offset: f32,
    pub shift: Vec3,
    pub distance: f32,
}

/// The clip for a sphere at `origin` against a shape with world `bounds` (`Gu::computeBounds`,
/// min/max); `None` when the sweep misses the combined bounds.
pub(crate) fn scene_clip(origin: Vec3, radius: f32, dir: Vec3, max: f32, bounds: (Vec3, Vec3)) -> Option<Clip> {
    scene_clip_box(origin, splat(radius), dir, max, bounds)
}

/// The same for any shape of world `extents`.
pub(crate) fn scene_clip_box(origin: Vec3, extents: Vec3, dir: Vec3, max: f32, bounds: (Vec3, Vec3)) -> Option<Clip> {
    let shrunk = px_min(max, MAX_SWEEP_DISTANCE);
    let e0 = extents * PRUNER_INFLATION;
    let (c0, x0) = center_extents(origin - e0, origin + e0);
    let (c1, x1) = center_extents(bounds.0, bounds.1);
    let comb = (x0 + x1) * 1.01;
    let (hit, tnear, tfar) = ray_aabb2(-comb, comb, c0 - c1, dir, shrunk);
    if !hit && tnear > tfar {
        return None;
    }
    let shifted = tnear > SURFACE_OFFSET;
    let offset = if shifted { tnear - SURFACE_OFFSET } else { 0.0 };
    let shift = if shifted { dir * offset } else { Vec3::ZERO };
    Some(Clip { offset, shift, distance: px_min(tfar, shrunk) - offset })
}
