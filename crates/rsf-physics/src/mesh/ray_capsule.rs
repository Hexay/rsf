//! `Gu::intersectRayCapsuleInternal` (PhysX 4.1 GuIntersectionRayCapsule.cpp, from the Magic
//! Software library), transcribed operation for operation.

use super::sweep_tri::{normalize, ray_sphere};
use crate::math::{Vec3, v3};

/// `PX_EPS_REAL`.
const EPS: f32 = f32::EPSILON;

/// Up to two ray parameters where the ray meets the capsule `p0`–`p1` of `radius`, and how many.
pub(crate) fn intersect(origin: Vec3, dir: Vec3, p0: Vec3, p1: Vec3, radius: f32) -> ([f32; 2], usize) {
    let mut s = [0.0f32; 2];
    let mut w = p1 - p0;
    let w_len = w.length();
    if w_len != 0.0 {
        w = w * (1.0 / w_len);
    }
    if w_len <= 1e-6 {
        let d0 = (origin - p0).length_squared();
        let d1 = (origin - p1).length_squared();
        let approx = (d0.max(d1) + radius) * 2.0;
        return match ray_sphere(origin, dir, approx, p0, radius) {
            Some(t) => ([t, 0.0], 1),
            None => (s, 0),
        };
    }
    let mut u = Vec3::ZERO;
    if w_len > 0.0 {
        if w.x.abs() >= w.y.abs() {
            let inv = 1.0 / (w.x * w.x + w.z * w.z).sqrt();
            u = v3(-w.z * inv, 0.0, w.x * inv);
        } else {
            let inv = 1.0 / (w.y * w.y + w.z * w.z).sqrt();
            u = v3(0.0, w.z * inv, -w.y * inv);
        }
    }
    let mut v = w.cross(u);
    normalize(&mut v);

    let mut d = v3(u.dot(dir), v.dot(dir), w.dot(dir));
    let d_len = d.length();
    let inv_d = if d_len != 0.0 { 1.0 / d_len } else { 0.0 };
    d = d * inv_d;
    let diff = origin - p0;
    let p = v3(u.dot(diff), v.dot(diff), w.dot(diff));
    let r2 = radius * radius;

    if d.z.abs() >= 1.0 - EPS || d_len < EPS {
        let axis = dir.dot(w);
        let discr = r2 - p.x * p.x - p.y * p.y;
        if axis < 0.0 && discr >= 0.0 {
            let root = discr.sqrt();
            return ([(p.z + root) * inv_d, -(w_len - p.z + root) * inv_d], 2);
        } else if axis > 0.0 && discr >= 0.0 {
            let root = discr.sqrt();
            return ([-(p.z + root) * inv_d, (w_len - p.z + root) * inv_d], 2);
        }
        return (s, 0);
    }

    let a = d.x * d.x + d.y * d.y;
    let mut b = p.x * d.x + p.y * d.y;
    let mut c = p.x * p.x + p.y * p.y - r2;
    let mut discr = b * b - a * c;
    if discr < 0.0 {
        return (s, 0);
    }
    let mut n = 0;
    if discr > 0.0 {
        let root = discr.sqrt();
        let inv = 1.0 / a;
        const SIDE_EPS: f32 = 1e-3;
        for t in [(-b - root) * inv, (-b + root) * inv] {
            let z = p.z + t * d.z;
            if z >= -SIDE_EPS && z <= w_len + SIDE_EPS {
                s[n] = t * inv_d;
                n += 1;
            }
        }
        if n == 2 {
            return (s, 2);
        }
    } else {
        let t = -b / a;
        let z = p.z + t * d.z;
        if 0.0 <= z && z <= w_len {
            return ([t * inv_d, 0.0], 1);
        }
    }

    // Bottom hemisphere (a = 1), then the top one.
    b += p.z * d.z;
    c += p.z * p.z;
    discr = b * b - c;
    if let Some(done) = hemisphere(&mut s, &mut n, b, discr, p.z, d.z, inv_d, |z| z <= 0.0) {
        return done;
    }
    b -= d.z * w_len;
    c += w_len * (w_len - 2.0 * p.z);
    discr = b * b - c;
    if let Some(done) = hemisphere(&mut s, &mut n, b, discr, p.z, d.z, inv_d, |z| z >= w_len) {
        return done;
    }
    (s, n)
}

/// One cap's roots kept where `on_cap`; `Some` once two parameters are found.
#[allow(clippy::too_many_arguments)]
fn hemisphere(
    s: &mut [f32; 2],
    n: &mut usize,
    b: f32,
    discr: f32,
    pz: f32,
    dz: f32,
    inv_d: f32,
    on_cap: impl Fn(f32) -> bool,
) -> Option<([f32; 2], usize)> {
    let (roots, k) = if discr > 0.0 {
        let root = discr.sqrt();
        ([-b - root, -b + root], 2)
    } else if discr == 0.0 {
        ([-b, 0.0], 1)
    } else {
        ([0.0; 2], 0)
    };
    for &t in &roots[..k] {
        if on_cap(pz + t * dz) {
            s[*n] = t * inv_d;
            *n += 1;
            if *n == 2 {
                return Some((*s, 2));
            }
        }
    }
    None
}
