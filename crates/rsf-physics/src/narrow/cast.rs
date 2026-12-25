//! Rays and sphere sweeps against convex shapes. Unity reports neither a ray starting inside a
//! collider nor a sweep starting in overlap ("Raycasts will not detect Colliders for which the
//! Raycast origin is inside the Collider"), so every function here returns `None` for those.

use super::gjk::{Obb, Support, distance};
use crate::math::Vec3;

/// `(t, normal)` of a hit along a unit `dir`.
pub(crate) type Cast = (f32, Vec3);

pub(crate) fn ray_sphere(
    origin: Vec3,
    dir: Vec3,
    max: f32,
    center: Vec3,
    radius: f32,
) -> Option<Cast> {
    let m = origin - center;
    let c = m.length_squared() - radius * radius;
    if c <= 0.0 {
        return None;
    }
    let b = m.dot(dir);
    if b > 0.0 {
        return None;
    }
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    (t >= 0.0 && t <= max).then(|| (t, (origin + dir * t - center).normalize_or_zero()))
}

/// Capsule `a`–`b` with `radius`: the cylinder body, then whichever cap sphere is nearer.
pub(crate) fn ray_capsule(
    origin: Vec3,
    dir: Vec3,
    max: f32,
    a: Vec3,
    b: Vec3,
    radius: f32,
) -> Option<Cast> {
    let (d, ..) = distance(&origin, &[a, b]);
    if d <= radius {
        return None;
    }
    let axis = b - a;
    let len2 = axis.length_squared();
    let mut best: Option<Cast> = None;
    let mut keep = |hit: Option<Cast>| {
        if let Some(h) = hit
            && best.is_none_or(|(t, _)| h.0 < t)
        {
            best = Some(h);
        }
    };
    if len2 > 0.0 {
        // Project out the axis: a 2D ray-circle problem in the plane perpendicular to it.
        let n = axis * (1.0 / len2.sqrt());
        let m = origin - a;
        let (md, dd) = (m.dot(n), dir.dot(n));
        let (mp, dp) = (m - n * md, dir - n * dd);
        let (qa, qb, qc) = (
            dp.length_squared(),
            mp.dot(dp),
            mp.length_squared() - radius * radius,
        );
        let disc = qb * qb - qa * qc;
        if qa > 0.0 && disc >= 0.0 {
            let t = (-qb - disc.sqrt()) / qa;
            let along = md + t * dd;
            if t >= 0.0 && t <= max && along >= 0.0 && along * along <= len2 {
                let p = origin + dir * t;
                keep(Some((t, (p - (a + n * along)).normalize_or_zero())));
            }
        }
    }
    keep(ray_sphere(origin, dir, max, a, radius));
    keep(ray_sphere(origin, dir, max, b, radius));
    best
}

/// PhysX 4.1.2's `Gu::raycast_box`: `(t, normal, point)`, the point solved in the box's frame
/// and transformed back. An origin inside the box is no hit (module doc).
pub(crate) fn ray_obb(origin: Vec3, dir: Vec3, max: f32, obb: &Obb) -> Option<(f32, Vec3, Vec3)> {
    use crate::math::physx::{rotate, rotate_inv};
    let local_o = rotate_inv(obb.rotation, origin - obb.center);
    let local_d = rotate_inv(obb.rotation, dir);
    let (impact, t, plane) = ray_aabb_intersect2(-obb.half, obb.half, local_o, local_d)?;
    if t > max {
        return None;
    }
    let mut n = Vec3::ZERO;
    let s = if impact.axis(plane) > 0.0 { 1.0 } else { -1.0 };
    match plane {
        0 => n.x = s,
        1 => n.y = s,
        _ => n.z = s,
    }
    Some((t, rotate(obb.rotation, n), rotate(obb.rotation, impact) + obb.center))
}

/// `Gu::rayAABBIntersect2` (`RAYAABB_EPSILON` on): `(impact, t, plane)`; `None` from inside.
fn ray_aabb_intersect2(min: Vec3, max: Vec3, ro: Vec3, rd: Vec3) -> Option<(Vec3, f32, usize)> {
    const EPS: f32 = 0.00001;
    let (mut coord, mut max_t, mut inside) = ([0.0f32; 3], [-1.0f32; 3], true);
    for i in 0..3 {
        let (o, d, lo, hi) = (ro.axis(i), rd.axis(i), min.axis(i), max.axis(i));
        // PX_IR: any non-zero bit pattern divides, -0 included
        if o < lo {
            (coord[i], inside) = (lo, false);
            if d.to_bits() != 0 {
                max_t[i] = (lo - o) / d;
            }
        } else if o > hi {
            (coord[i], inside) = (hi, false);
            if d.to_bits() != 0 {
                max_t[i] = (hi - o) / d;
            }
        }
    }
    if inside {
        return None;
    }
    let mut plane = 0;
    if max_t[1] > max_t[plane] {
        plane = 1;
    }
    if max_t[2] > max_t[plane] {
        plane = 2;
    }
    let t = max_t[plane];
    if t.is_sign_negative() {
        return None;
    }
    for i in (0..3).filter(|&i| i != plane) {
        coord[i] = ro.axis(i) + t * rd.axis(i);
        if coord[i] < min.axis(i) - EPS || coord[i] > max.axis(i) + EPS {
            return None;
        }
    }
    Some((Vec3 { x: coord[0], y: coord[1], z: coord[2] }, t, plane))
}

/// Conservative advancement: the first `t` at which the point `origin + dir*t` comes within
/// `margin` of `shape`: a sphere sweep of radius `margin`. Not for rays: near margin 0 the direction to
/// the shape is rounding noise, and the cast misses or overshoots.
pub(crate) fn cast_convex(
    shape: &impl Support,
    margin: f32,
    origin: Vec3,
    dir: Vec3,
    max: f32,
) -> Option<Cast> {
    const TOLERANCE: f32 = 1e-5;
    let mut t = 0.0f32;
    let mut x = origin;
    for _ in 0..64 {
        let (d, _, on_shape) = distance(&x, shape);
        if d <= margin + TOLERANCE {
            if t == 0.0 {
                return None;
            }
            let n = if d > 0.0 {
                (x - on_shape) * (1.0 / d)
            } else {
                -dir
            };
            return Some((t, n));
        }
        let n = (x - on_shape) * (1.0 / d);
        let closing = -dir.dot(n);
        if closing <= 1e-7 {
            return None;
        }
        let step = (d - margin) / closing;
        t += step;
        if t > max {
            return None;
        }
        // Not `origin + dir * t`: its rounding grows with `t` past the tolerance.
        x = x + dir * step;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Quat, v3};

    const X: Vec3 = v3(1.0, 0.0, 0.0);

    #[test]
    fn sphere_front_hit_and_inside_start() {
        let (t, n) = ray_sphere(v3(-5.0, 0.0, 0.0), X, 100.0, Vec3::ZERO, 1.0).unwrap_or_default();
        assert_eq!((t, n), (4.0, v3(-1.0, 0.0, 0.0)));
        assert!(ray_sphere(Vec3::ZERO, X, 100.0, Vec3::ZERO, 1.0).is_none());
        assert!(ray_sphere(v3(-5.0, 0.0, 0.0), X, 3.9, Vec3::ZERO, 1.0).is_none());
    }

    #[test]
    fn capsule_body_and_cap() {
        let (a, b) = (v3(0.0, -1.0, 0.0), v3(0.0, 1.0, 0.0));
        let (t, n) = ray_capsule(v3(-5.0, 0.5, 0.0), X, 100.0, a, b, 0.5).unwrap_or_default();
        assert!((t - 4.5).abs() < 1e-6 && (n.x + 1.0).abs() < 1e-6);
        let (t, _) = ray_capsule(v3(0.0, 5.0, 0.0), v3(0.0, -1.0, 0.0), 100.0, a, b, 0.5)
            .unwrap_or_default();
        assert!((t - 3.5).abs() < 1e-6, "{t}");
    }

    #[test]
    fn obb_rotated_face_hit() {
        let obb = Obb {
            center: v3(10.0, 0.0, 0.0),
            rotation: crate::math::unity::euler(0.0, 90.0, 0.0),
            half: v3(1.0, 1.0, 3.0),
        };
        // A 90° yaw turns the 3 m z extent onto x.
        let (t, n, p) = ray_obb(Vec3::ZERO, X, 100.0, &obb).unwrap_or_default();
        assert!(
            (t - 7.0).abs() < 1e-5 && (n.x + 1.0).abs() < 1e-5 && (p.x - 7.0).abs() < 1e-5,
            "{t} {n:?} {p:?}"
        );
        assert!(ray_obb(v3(10.0, 0.0, 0.0), X, 100.0, &obb).is_none());
    }

    #[test]
    fn sphere_sweep_against_a_box_face_and_edge() {
        let obb = Obb {
            center: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            half: Vec3::ONE,
        };
        let (t, n) = cast_convex(&obb, 0.5, v3(-5.0, 0.0, 0.0), X, 100.0).unwrap_or_default();
        assert!(
            (t - 3.5).abs() < 1e-4 && (n.x + 1.0).abs() < 1e-4,
            "{t} {n:?}"
        );
        // Grazing the top edge: passes 1.3 above the centre, so it touches the rounded edge.
        let (t, _) = cast_convex(&obb, 0.5, v3(-5.0, 1.3, 0.0), X, 100.0).unwrap_or_default();
        let expected = 5.0 - 1.0 - (0.25f32 - 0.09).sqrt();
        assert!((t - expected).abs() < 1e-3, "{t} vs {expected}");
        assert!(cast_convex(&obb, 0.5, v3(-5.0, 1.6, 0.0), X, 100.0).is_none());
    }

    #[test]
    fn convex_ray_matches_the_analytic_box() {
        let obb = Obb {
            center: v3(3.0, 1.0, -2.0),
            rotation: crate::math::unity::euler(10.0, 30.0, 5.0),
            half: v3(1.0, 2.0, 0.5),
        };
        let (o, d) = (v3(-4.0, 1.2, -2.1), X);
        let (a, ..) = ray_obb(o, d, 100.0, &obb).unwrap_or_default();
        let (b, _) = cast_convex(&obb, 0.0, o, d, 100.0).unwrap_or_default();
        assert!(a > 0.0 && (a - b).abs() < 1e-3, "{a} vs {b}");
    }
}
