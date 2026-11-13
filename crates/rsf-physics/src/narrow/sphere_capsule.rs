//! PhysX 4.1's sphere swept against a capsule: `sweepCapsule_CapsuleGeom` → `Gu::sweepCapsuleCapsule`
//! with the sphere as a zero-length capsule. It casts back from the capsule's centre against the
//! sphere extruded along the capsule's segment and inflated by both radii (four ray-capsule tests;
//! the extruded quad is degenerate for a sphere), then takes the contact from `edgeEdgeDist`.

use crate::math::Vec3;
use crate::math::px_query::{scene_clip, splat};
use crate::shape::PxSegment;
use crate::mesh::sweep_tri::{normalize, point_segment_squared, ray_capsule};

/// `edgeEdgeDist`: closest points of segments `p + a·[0,1]` and `q + b·[0,1]`.
pub(crate) fn edge_edge_dist(p: Vec3, a: Vec3, q: Vec3, b: Vec3) -> (Vec3, Vec3) {
    let t_ = q - p;
    let (a_a, b_b, a_b, a_t, b_t) = (a.dot(a), b.dot(b), a.dot(b), a.dot(t_), b.dot(t_));
    let clamp = |t: f32| t.clamp(0.0, 1.0);
    let denom = a_a * b_b - a_b * a_b;
    let mut t = if denom != 0.0 { clamp((a_t * b_b - b_t * a_b) / denom) } else { 0.0 };
    let along_a = |num: f32| if a_a != 0.0 { clamp(num / a_a) } else { 0.0 };
    let u = if b_b != 0.0 {
        let u = (t * a_b - b_t) / b_b;
        if u < 0.0 {
            t = along_a(a_t);
            0.0
        } else if u > 1.0 {
            t = along_a(a_b + a_t);
            1.0
        } else {
            u
        }
    } else {
        t = along_a(a_t);
        0.0
    };
    (p + a * t, q + b * u)
}

/// `sweep_sphere_capsule` as `PxScene::sweep` runs it (`GeomQueryAny::geomHit`): the capsule's
/// `Gu::computeBounds` (`|half| + radius`) clips the sweep, a far start moves the shape pose back,
/// and the segment comes from that moved pose (`getCapsuleSegment`).
pub(crate) fn sweep_sphere_capsule_scene(
    center: Vec3,
    radius: f32,
    dir: Vec3,
    max: f32,
    seg: PxSegment,
    capsule_radius: f32,
) -> Option<(f32, Vec3, Vec3)> {
    let ext = seg.half.abs() + splat(capsule_radius);
    let clip = scene_clip(center, radius, dir, max, (seg.center - ext, seg.center + ext))?;
    let (p0, p1) = PxSegment { center: seg.center - clip.shift, half: seg.half }.ends();
    let (t, point, normal) = sweep_sphere_capsule(center, radius, dir, clip.distance, p0, p1, capsule_radius)?;
    Some((t + clip.offset, point + clip.shift, normal))
}

/// `(distance, point, normal)` of a sphere at `center` swept along unit `dir` against the capsule
/// `p0`–`p1` (PhysX's order: `p0 = pose.p + basis0 · halfHeight`); `None` for no hit within `max`
/// or an initial overlap.
pub(crate) fn sweep_sphere_capsule(
    center: Vec3,
    radius: f32,
    dir: Vec3,
    max: f32,
    p0: Vec3,
    p1: Vec3,
    capsule_radius: f32,
) -> Option<(f32, Vec3, Vec3)> {
    let sum = radius + capsule_radius;
    if point_segment_squared(p0, p1 - p0, center) < sum * sum {
        return None;
    }
    let back = -dir;
    let extent = p1 - p0;
    let d = extent * 0.5;
    let (lo, hi) = (center - d, center + d);
    let origin = (p0 + p1) * 0.5;
    let mut best = max;
    let mut hit = false;
    for (a, b) in [(lo, lo), (lo, hi), (hi, hi), (lo, hi)] {
        if let Some(w) = ray_capsule(origin, back, a, b, sum)
            && w >= 0.0
            && w <= best
        {
            best = w;
            hit = true;
        }
    }
    if !hit {
        return None;
    }
    let at = center - back * best;
    // The sphere's own segment: `p01 - p00`, +0 for finite input.
    let edge0 = Vec3::ZERO;
    let (x, y) = edge_edge_dist(at, edge0, p0, extent);
    let mut normal = x - y;
    if normalize(&mut normal) < 0.001 {
        normal = extent.cross(edge0);
        if normalize(&mut normal) < 0.001 {
            let (x, y) = edge_edge_dist(center, Vec3::ZERO, p0, extent);
            normal = x - y;
            normalize(&mut normal);
        }
    }
    let point = (x * capsule_radius + y * radius) * (1.0 / (radius + capsule_radius));
    Some((best, point, normal))
}
