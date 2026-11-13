//! PhysX's SSE2 `Ps::aos` vector maths as UnityPlayer.so runs it: no FMA, `V3Dot` summed pairwise
//! over four lanes (`(y·y' + w·w') + (x·x' + z·z')`, w = 0), divisions not reciprocals.

use crate::math::{Quat, Vec3, v3};

/// `V3Dot` (SSE2, no `_mm_dp_ps`).
pub(crate) fn dot(a: Vec3, b: Vec3) -> f32 {
    (a.y * b.y + 0.0) + (a.x * b.x + a.z * b.z)
}

/// `V3Cross`.
pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}

/// `V3Neg`: `0 − a` (a +0 stays +0).
pub(crate) fn neg(a: Vec3) -> Vec3 {
    v3(0.0 - a.x, 0.0 - a.y, 0.0 - a.z)
}

pub(crate) fn scale(a: Vec3, s: f32) -> Vec3 {
    v3(a.x * s, a.y * s, a.z * s)
}

/// `V3Normalize`: `a / sqrt(dot(a, a))`.
pub(crate) fn normalize(a: Vec3) -> Vec3 {
    let l = dot(a, a).sqrt();
    v3(a.x / l, a.y / l, a.z / l)
}

/// `V3NormalizeSafe`: `unsafe_value` unless the length exceeds `FLT_EPSILON`.
pub(crate) fn normalize_safe(a: Vec3, unsafe_value: Vec3) -> Vec3 {
    let l = dot(a, a).sqrt();
    if l > f32::EPSILON { v3(a.x / l, a.y / l, a.z / l) } else { unsafe_value }
}

/// `QuatConjugate`: `V4Neg` on xyz.
pub(crate) fn conjugate(q: Quat) -> Quat {
    crate::math::quat(0.0 - q.x, 0.0 - q.y, 0.0 - q.z, q.w)
}

/// `(u·dot(u, v) + (cross(u, v)·±w + v·(w² − ½)))·2`, `QuatRotate` (+) / `QuatRotateInv` (−).
fn rotate_signed(q: Quat, v: Vec3, inverse: bool) -> Vec3 {
    let u = v3(q.x, q.y, q.z);
    let a = scale(v, q.w * q.w + -0.5);
    let c = scale(cross(u, v), q.w);
    let temp = if inverse { a - c } else { c + a };
    scale(scale(u, dot(u, v)) + temp, 2.0)
}

pub(crate) fn quat_rotate(q: Quat, v: Vec3) -> Vec3 {
    rotate_signed(q, v, false)
}

pub(crate) fn quat_rotate_inv(q: Quat, v: Vec3) -> Vec3 {
    rotate_signed(q, v, true)
}

/// `QuatTransform`: `(…)·2 + p`, one add after the scale.
pub(crate) fn quat_transform(q: Quat, p: Vec3, v: Vec3) -> Vec3 {
    quat_rotate(q, v) + p
}
