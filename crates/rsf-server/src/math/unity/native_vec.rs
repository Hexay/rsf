//! UnityPlayer.so's native `Vector3` internal calls, transcribed from build 26139947's Linux player
//! (`Vector3::Internal_RotateTowards_Injected` → `RotateTowards`, `Matrix3x3f::SetAxisAngle`):
//! per-op f32, glibc `sqrtf`/`acosf`/`sinf`/`cosf`.
// the player's `ucomiss` branches: NaN takes the `!(a > b)` side
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use rsf_physics::{Vec3, v3};

const EPSILON: f32 = 1e-5;

fn dot(a: Vec3, b: Vec3) -> f32 {
    (a.x * b.x + a.y * b.y) + a.z * b.z
}

fn div(v: Vec3, s: f32) -> Vec3 {
    v3(v.x / s, v.y / s, v.z / s)
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}

/// `MoveTowards`: the step is the unit delta times `max`; a tiny delta stays at `from`.
fn move_towards(from: Vec3, to: Vec3, max: f32) -> Vec3 {
    let d = to - from;
    let sq = dot(d, d);
    if !(sq > max * max) {
        return to;
    }
    let len = sq.sqrt();
    if !(len > EPSILON) {
        return from;
    }
    let u = div(d, len);
    v3(from.x + u.x * max, from.y + u.y * max, from.z + u.z * max)
}

/// `Matrix3x3f::SetAxisAngle` times `v`: rows summed `(m0·x + m1·y) + m2·z`.
fn rotate_axis_angle(axis: Vec3, rad: f32, v: Vec3) -> Vec3 {
    let (s, c) = (rad.sin(), rad.cos());
    let (x, y, z) = (axis.x, axis.y, axis.z);
    let oc = 1.0 - c;
    let (xy, yz, zx) = (x * y, y * z, z * x);
    let row = |a: f32, b: f32, d: f32| (a * v.x + b * v.y) + d * v.z;
    v3(
        row(oc * (x * x) + c, oc * xy - z * s, oc * zx + y * s),
        row(oc * xy + z * s, oc * (y * y) + c, oc * yz - x * s),
        row(oc * zx - y * s, oc * yz + x * s, oc * (z * z) + c),
    )
}

/// `OrthoNormalVectorFast`
fn ortho_normal(n: Vec3) -> Vec3 {
    if n.z.abs() > std::f32::consts::FRAC_1_SQRT_2 {
        let k = 1.0 / (n.y * n.y + n.z * n.z).sqrt();
        v3(0.0, -n.z * k, n.y * k)
    } else {
        let k = 1.0 / (n.x * n.x + n.y * n.y).sqrt();
        v3(-n.y * k, n.x * k, 0.0)
    }
}

/// port: Vector3.RotateTowards (native; the opposite-direction branch is Unity's reference source,
/// not checked against the disassembly)
#[crate::probe::hit]
pub fn rotate_towards(from: Vec3, to: Vec3, max_rad: f32, max_mag: f32) -> Vec3 {
    let (lm, rm) = (dot(from, from).sqrt(), dot(to, to).sqrt());
    if !(lm > EPSILON && rm > EPSILON) {
        return move_towards(from, to, max_mag);
    }
    let (ln, rn) = (div(from, lm), div(to, rm));
    let d = dot(ln, rn);
    if d > 1.0 - EPSILON {
        return move_towards(from, to, max_mag);
    }
    let r = if d < -1.0 + EPSILON {
        rotate_axis_angle(ortho_normal(ln), max_rad, ln)
    } else {
        let angle = d.acos();
        let c = cross(ln, rn);
        let axis = div(c, dot(c, c).sqrt());
        rotate_axis_angle(axis, if angle < max_rad { angle } else { max_rad }, ln)
    };
    let delta = rm - lm;
    let m = if delta > 0.0 { lm + if max_mag < delta { max_mag } else { delta } } else { lm - if max_mag < -delta { max_mag } else { -delta } };
    v3(r.x * m, r.y * m, r.z * m)
}
