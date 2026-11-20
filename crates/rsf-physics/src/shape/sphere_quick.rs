//! Closed-form sphere-volume overlaps that decide `Geom::overlaps` without GJK when the answer
//! cannot depend on GJK's rounding: sphere–sphere replays GJK's own arithmetic; capsules and
//! boxes compare an f64 distance against the threshold and leave anything within `margin` of it
//! (or non-finite) to GJK, so membership never flips (oracle: `tests` below).

use super::Geom;
use crate::math::Vec3;
use crate::narrow::gjk::Obb;

type D3 = [f64; 3];

fn d3(v: Vec3) -> D3 {
    [f64::from(v.x), f64::from(v.y), f64::from(v.z)]
}

fn sub(a: D3, b: D3) -> D3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: D3, b: D3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn mag(v: Vec3) -> f64 {
    f64::from(v.x.abs().max(v.y.abs()).max(v.z.abs()))
}

/// Bound on GJK's f32 error: ulps of the world coordinates plus its 1e-6 relative stop.
fn margin(coords: f64, dist: f64) -> f64 {
    1e-3 + 1e-5 * (coords + dist)
}

/// `Some(overlaps)` when the closed form is certain to agree with GJK; `None`: ask GJK.
pub(super) fn decide(geom: &Geom, center: Vec3, radius: f32) -> Option<bool> {
    match geom {
        Geom::Sphere { center: c, radius: r } => {
            // GJK on two points: one step, `v = a - b`, zero under 1e-14 (gjk::distance).
            let vv = (center - *c).length_squared();
            if !vv.is_finite() {
                return None;
            }
            let d = if vv < 1e-14 { 0.0 } else { vv.sqrt() };
            Some(d - radius <= *r)
        }
        Geom::Capsule { a, b, radius: r, .. } => {
            let (p, a64, b64) = (d3(center), d3(*a), d3(*b));
            let (ab, ap) = (sub(b64, a64), sub(p, a64));
            let len = dot(ab, ab);
            let t = if len > 0.0 { (dot(ap, ab) / len).clamp(0.0, 1.0) } else { 0.0 };
            let q = [ap[0] - ab[0] * t, ap[1] - ab[1] * t, ap[2] - ab[2] * t];
            let d = dot(q, q).sqrt();
            let coords = mag(center).max(mag(*a)).max(mag(*b));
            certain(d - f64::from(radius) - f64::from(*r), margin(coords, d))
        }
        Geom::Box(obb) => {
            let d = point_obb(center, obb)?;
            let coords = mag(center).max(mag(obb.center)) + mag(obb.half);
            certain(d - f64::from(radius), margin(coords, d))
        }
        Geom::Mesh { .. } => None,
    }
}

fn certain(gap: f64, margin: f64) -> Option<bool> {
    (gap.abs() > margin).then_some(gap <= 0.0)
}

/// Distance from `p` to the box; `None` when its axes are not orthonormal (a scaled rotation).
fn point_obb(p: Vec3, obb: &Obb) -> Option<f64> {
    let axes = obb.axes().map(d3);
    for i in 0..3 {
        for j in 0..3 {
            let want = if i == j { 1.0 } else { 0.0 };
            if (dot(axes[i], axes[j]) - want).abs() > 1e-5 {
                return None;
            }
        }
    }
    let rel = sub(d3(p), d3(obb.center));
    let half = d3(obb.half);
    let mut out = 0.0;
    for i in 0..3 {
        let s = dot(rel, axes[i]);
        let excess = s.abs() - half[i].abs();
        if excess > 0.0 {
            out += excess * excess;
        }
    }
    Some(out.sqrt())
}

#[cfg(test)]
#[path = "sphere_quick_tests.rs"]
mod tests;
