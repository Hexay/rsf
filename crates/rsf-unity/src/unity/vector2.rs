//! `UnityEngine.Vector2` managed members on [`Vec2`] (unity-26139947 decompile), Mono-wide: a
//! field store or return rounds once.

use super::structs::{Vec2, vec2};
use crate::mathf;

fn wide(v: f32) -> f64 {
    v as f64
}

/// port: Vector2.zero
#[cover]
pub fn zero2() -> Vec2 {
    Vec2::ZERO
}

/// port: Vector2.one
#[cover]
pub fn one2() -> Vec2 {
    vec2(1.0, 1.0)
}

/// port: Vector2.op_Addition
#[cover]
pub fn add2(a: Vec2, b: Vec2) -> Vec2 {
    vec2(a.x + b.x, a.y + b.y)
}

/// port: Vector2.op_Subtraction
#[cover]
pub fn sub2(a: Vec2, b: Vec2) -> Vec2 {
    vec2(a.x - b.x, a.y - b.y)
}

/// port: Vector2.op_Multiply(Vector2,Vector2)
#[cover]
pub fn mul2(a: Vec2, b: Vec2) -> Vec2 {
    vec2(a.x * b.x, a.y * b.y)
}

/// port: Vector2.op_Division(Vector2,Vector2)
#[cover]
pub fn div2(a: Vec2, b: Vec2) -> Vec2 {
    vec2(a.x / b.x, a.y / b.y)
}

/// port: Vector2.op_Multiply(Vector2,float)
#[cover]
pub fn scale2(a: Vec2, d: f32) -> Vec2 {
    vec2(a.x * d, a.y * d)
}

/// port: Vector2.op_Multiply(float,Vector2)
#[cover]
pub fn scale2_f(d: f32, a: Vec2) -> Vec2 {
    vec2(a.x * d, a.y * d)
}

/// port: Vector2.op_Division(Vector2,float)
#[cover]
pub fn div2_f(a: Vec2, d: f32) -> Vec2 {
    vec2(a.x / d, a.y / d)
}

/// port: Vector2.op_UnaryNegation — IL `neg` (0 gives -0).
#[cover]
pub fn neg2(a: Vec2) -> Vec2 {
    vec2(-a.x, -a.y)
}

/// port: Vector2.op_Equality — the squared distance rounds, as `Vector3.op_Equality` (`eq_v`).
#[cover]
pub fn eq2(a: Vec2, b: Vec2) -> bool {
    let (x, y) = (a.x - b.x, a.y - b.y);
    ((wide(x) * wide(x) + wide(y) * wide(y)) as f32) < 9.9999994e-11
}

/// port: Vector2.op_Inequality
#[cover]
pub fn ne2(a: Vec2, b: Vec2) -> bool {
    !eq2(a, b)
}

/// port: Vector2.Dot(Vector2,Vector2)
#[cover]
pub fn dot2(a: Vec2, b: Vec2) -> f32 {
    (wide(a.x) * wide(b.x) + wide(a.y) * wide(b.y)) as f32
}

/// port: Vector2.sqrMagnitude
/// port: Vector2.SqrMagnitude(Vector2)
#[cover]
pub fn sqr_magnitude2(a: Vec2) -> f32 {
    (wide(a.x) * wide(a.x) + wide(a.y) * wide(a.y)) as f32
}

/// port: Vector2.magnitude
#[cover]
pub fn magnitude2(a: Vec2) -> f32 {
    (wide(a.x) * wide(a.x) + wide(a.y) * wide(a.y)).sqrt() as f32
}

/// port: Vector2.Distance(Vector2,Vector2) — the deltas are float locals, the sum is wide.
#[cover]
pub fn distance2(a: Vec2, b: Vec2) -> f32 {
    magnitude2(sub2(a, b))
}

/// port: Vector2.normalized — `Normalize(in this)`.
#[cover]
pub fn normalized2(a: Vec2) -> Vec2 {
    let (x, y) = super::normalized_2(a.x, a.y);
    vec2(x, y)
}

/// port: Vector2.LerpUnclamped(Vector2,Vector2,float)
#[cover]
pub fn lerp_unclamped2(a: Vec2, b: Vec2, t: f32) -> Vec2 {
    let l = |a: f32, b: f32| (wide(a) + (wide(b) - wide(a)) * wide(t)) as f32;
    vec2(l(a.x, b.x), l(a.y, b.y))
}

/// port: Vector2.Lerp(Vector2,Vector2,float) — `t` clamped.
#[cover]
pub fn lerp2(a: Vec2, b: Vec2, t: f32) -> Vec2 {
    lerp_unclamped2(a, b, mathf::clamp01(t))
}

/// port: Vector2.Scale(Vector2,Vector2)
#[cover]
pub fn scale2_v(a: Vec2, b: Vec2) -> Vec2 {
    mul2(a, b)
}

/// port: Vector2.Min(Vector2,Vector2)
#[cover]
pub fn min2(a: Vec2, b: Vec2) -> Vec2 {
    vec2(mathf::min(a.x, b.x), mathf::min(a.y, b.y))
}

/// port: Vector2.Max(Vector2,Vector2)
#[cover]
pub fn max2(a: Vec2, b: Vec2) -> Vec2 {
    vec2(mathf::max(a.x, b.x), mathf::max(a.y, b.y))
}
