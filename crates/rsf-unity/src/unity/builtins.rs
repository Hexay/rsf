//! Managed `Vector3`/`Quaternion`/`Bounds` members the emitter calls (unity-26139947 decompile):
//! static readonly constants, operators and thin wrappers over the native ports.

use rsf_physics::{Quat, Vec3, v3};

use super::structs::{Bounds, bounds_max, bounds_min, bounds_set_min_max};
use super::{eq_v, euler, look_rotation, up};
use crate::mathf;

/// port: Quaternion.identity
#[cover]
pub fn identity() -> Quat {
    Quat::IDENTITY
}

/// port: Quaternion.Euler(float,float,float) — each `x * Deg2Rad` stores into a Vector3 field, as `euler` does.
#[cover]
pub fn euler3(x: f32, y: f32, z: f32) -> Quat {
    euler(v3(x, y, z))
}

/// port: Quaternion.LookRotation(Vector3) — `upwards` = `Vector3.up`.
#[cover]
pub fn look_rotation_fwd(forward: Vec3) -> Quat {
    look_rotation(forward, up())
}

/// port: Vector3.forward
#[cover]
pub fn forward() -> Vec3 {
    v3(0.0, 0.0, 1.0)
}

/// port: Vector3.back
#[cover]
pub fn back() -> Vec3 {
    v3(0.0, 0.0, -1.0)
}

/// port: Vector3.down
#[cover]
pub fn down() -> Vec3 {
    v3(0.0, -1.0, 0.0)
}

/// port: Vector3.left
#[cover]
pub fn left() -> Vec3 {
    v3(-1.0, 0.0, 0.0)
}

/// port: Vector3.right
#[cover]
pub fn right() -> Vec3 {
    v3(1.0, 0.0, 0.0)
}

/// port: Vector3.one
#[cover]
pub fn one() -> Vec3 {
    Vec3::ONE
}

/// port: Vector3.op_UnaryNegation — the decompile's `0f - a.x` is IL `neg` (0 gives -0).
#[cover]
pub fn neg_v(a: Vec3) -> Vec3 {
    v3(-a.x, -a.y, -a.z)
}

/// port: Vector3.op_Inequality
#[cover]
pub fn ne_v(a: Vec3, b: Vec3) -> bool {
    !eq_v(a, b)
}

/// port: Vector3.op_Multiply(float,Vector3)
#[cover]
pub fn scale_fv(d: f32, a: Vec3) -> Vec3 {
    v3(a.x * d, a.y * d, a.z * d)
}

/// port: Vector3.Scale(Vector3,Vector3)
#[cover]
pub fn scale_vv(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.x * b.x, a.y * b.y, a.z * b.z)
}

/// port: Vector3.Min(Vector3,Vector3) — `Mathf.Min` per component.
#[cover]
pub fn min_v(a: Vec3, b: Vec3) -> Vec3 {
    v3(mathf::min(a.x, b.x), mathf::min(a.y, b.y), mathf::min(a.z, b.z))
}

/// port: Vector3.Max(Vector3,Vector3) — `Mathf.Max` per component.
#[cover]
pub fn max_v(a: Vec3, b: Vec3) -> Vec3 {
    v3(mathf::max(a.x, b.x), mathf::max(a.y, b.y), mathf::max(a.z, b.z))
}

/// port: Bounds.Encapsulate(Vector3) — `SetMinMax(Min(min, point), Max(max, point))`.
#[cover]
pub fn bounds_encapsulate(b: &mut Bounds, point: Vec3) {
    let (lo, hi) = (min_v(bounds_min(*b), point), max_v(bounds_max(*b), point));
    bounds_set_min_max(b, lo, hi);
}

/// port: Bounds.Encapsulate(Bounds) — its min, then its max (read before either store).
#[cover]
pub fn bounds_encapsulate_b(b: &mut Bounds, other: Bounds) {
    let (lo, hi) = (bounds_min(other), bounds_max(other));
    bounds_encapsulate(b, lo);
    bounds_encapsulate(b, hi);
}
