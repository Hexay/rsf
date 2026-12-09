//! Managed `Vector3`/`Vector2` helpers and Rust.Global's `Vector3Ex.Distance2D`, Mono-wide
//! (unity-26139947 decompile; oracle rows `v_lerp`, `clamp_magnitude`, `project_on_plane`,
//! `v2_reflect`, `distance_2d`).

use rsf_physics::{Vec3, v3};

use super::{dot_v, sqr_magnitude};
use crate::mathf;

fn wide(v: f32) -> f64 {
    v as f64
}

/// port: Vector3.LerpUnclamped
#[cover]
pub fn lerp_unclamped_v(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    let l = |a: f32, b: f32| (wide(a) + (wide(b) - wide(a)) * wide(t)) as f32;
    v3(l(a.x, b.x), l(a.y, b.y), l(a.z, b.z))
}

/// port: Vector3.Lerp — `t` clamped.
#[cover]
pub fn lerp_v(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    lerp_unclamped_v(a, b, mathf::clamp01(t))
}

/// port: Vector3.ClampMagnitude — unit components times `max` past `max²`.
#[cover]
pub fn clamp_magnitude(v: Vec3, max: f32) -> Vec3 {
    let sq = sqr_magnitude(v);
    if wide(sq) > wide(max) * wide(max) {
        let m = wide(sq).sqrt() as f32;
        return v3(v.x / m * max, v.y / m * max, v.z / m * max);
    }
    v
}

/// port: Vector3.ProjectOnPlane — `v` itself for a normal below `Mathf.Epsilon` squared length.
#[cover]
pub fn project_on_plane(v: Vec3, normal: Vec3) -> Vec3 {
    let sq = dot_v(normal, normal);
    if sq < mathf::EPSILON {
        return v;
    }
    let k = dot_v(v, normal) / sq;
    let p = |a: f32, n: f32| (wide(a) - wide(n) * wide(k)) as f32;
    v3(p(v.x, normal.x), p(v.y, normal.y), p(v.z, normal.z))
}

/// port: Vector3.Project — zero for a normal below `Mathf.Epsilon` squared length.
#[cover]
pub fn project(v: Vec3, normal: Vec3) -> Vec3 {
    let sq = dot_v(normal, normal);
    if sq < mathf::EPSILON {
        return v3(0.0, 0.0, 0.0);
    }
    let k = (wide(dot_v(v, normal)) / wide(sq)) as f32;
    let p = |n: f32| (wide(n) * wide(k)) as f32;
    v3(p(normal.x), p(normal.y), p(normal.z))
}

/// port: Vector3.SmoothDamp(Vector3,Vector3,ref Vector3,float,float,float) — `vel` = `ref currentVelocity`.
#[cover]
pub fn smooth_damp_v(current: Vec3, target: Vec3, vel: &mut Vec3, smooth_time: f32, max_speed: f32, dt: f32) -> Vec3 {
    let w = wide;
    let smooth_time = mathf::max(0.0001, smooth_time);
    let num4 = (2.0 / w(smooth_time)) as f32;
    let x = w((w(num4) * w(dt)) as f32);
    let num6 = (1.0 / (1.0 + x + w(0.48) * x * x + w(0.235) * x * x * x)) as f32;
    let mut d = [current.x - target.x, current.y - target.y, current.z - target.z];
    let num10 = (w(max_speed) * w(smooth_time)) as f32;
    let num11 = (w(num10) * w(num10)) as f32;
    let num12 = d.iter().fold(0.0, |s, &c| s + w(c) * w(c)) as f32;
    if num12 > num11 {
        let num13 = w(num12).sqrt() as f32;
        d = d.map(|c| (w(c) / w(num13) * w(num10)) as f32);
    }
    let (c, t, v) = ([current.x, current.y, current.z], [target.x, target.y, target.z], [vel.x, vel.y, vel.z]);
    let step: [f32; 3] = std::array::from_fn(|k| ((w(v[k]) + w(num4) * w(d[k])) * w(dt)) as f32);
    let nv: [f32; 3] = std::array::from_fn(|k| ((w(v[k]) - w(num4) * w(step[k])) * w(num6)) as f32);
    let mut r: [f32; 3] = std::array::from_fn(|k| (w((w(c[k]) - w(d[k])) as f32) + (w(d[k]) + w(step[k])) * w(num6)) as f32);
    *vel = v3(nv[0], nv[1], nv[2]);
    let ahead = (0..3).fold(0.0, |s, k| s + w(t[k] - c[k]) * w(r[k] - t[k]));
    if ahead > 0.0 {
        r = t;
        *vel = v3(((w(r[0]) - w(t[0])) / w(dt)) as f32, ((w(r[1]) - w(t[1])) / w(dt)) as f32, ((w(r[2]) - w(t[2])) / w(dt)) as f32);
    }
    v3(r[0], r[1], r[2])
}

/// port: Vector2.Reflect — on (x, y) pairs.
#[cover]
pub fn reflect_2(dir: (f32, f32), normal: (f32, f32)) -> (f32, f32) {
    let dot = (wide(normal.0) * wide(dir.0) + wide(normal.1) * wide(dir.1)) as f32;
    let k = -2.0 * dot;
    let r = |n: f32, d: f32| (wide(k) * wide(n) + wide(d)) as f32;
    (r(normal.0, dir.0), r(normal.1, dir.1))
}

/// port: Vector3Ex.MagnitudeXZ — `Mathf.Sqrt` narrows its argument.
#[cover]
pub fn magnitude_xz(v: Vec3) -> f32 {
    let sq = (wide(v.x) * wide(v.x) + wide(v.z) * wide(v.z)) as f32;
    wide(sq).sqrt() as f32
}

/// port: Vector3Ex.Distance2D
#[cover]
pub fn distance_2d(a: Vec3, b: Vec3) -> f32 {
    magnitude_xz(v3(a.x - b.x, 0.0, a.z - b.z))
}
