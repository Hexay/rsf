//! `UnityEngine.Vector2`, `Ray` and `Bounds` as values, with their managed members (unity-26139947
//! decompile, `UnityEngine/{Vector2,Ray,Bounds}.cs`), Mono-wide: each field store rounds once.
//! `rsre emit` computes with these types (research/emit/DESIGN.md § Values).

use rsf_physics::{Vec3, v3};

pub use super::matrix::{Bounds, Matrix4x4};

fn wide(v: f32) -> f64 {
    v as f64
}

/// A `UnityEngine.Vector2`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };
}

/// A `UnityEngine.Ray`: `direction` is unit length (or zero) after the constructor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    pub const ZERO: Self = Self { origin: Vec3::ZERO, direction: Vec3::ZERO };
}

impl Bounds {
    pub const ZERO: Self = Self { center: Vec3::ZERO, extents: Vec3::ZERO };
}

/// port: Vector2..ctor(float,float)
#[cover]
pub fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

/// port: Vector2.op_Implicit(Vector3)
#[cover]
pub fn vec2_from_v3(v: Vec3) -> Vec2 {
    Vec2 { x: v.x, y: v.y }
}

/// port: Vector2.op_Implicit(Vector2) — to `Vector3` (z = 0).
#[cover]
pub fn v3_from_vec2(v: Vec2) -> Vec3 {
    v3(v.x, v.y, 0.0)
}

/// port: Vector3.Normalize() — in place: `x /= magnitude` per component above 1e-5, else zero.
#[cover]
pub fn normalize(v: &mut Vec3) {
    let n = super::magnitude(*v);
    *v = if n > 1e-5 { v3((wide(v.x) / wide(n)) as f32, (wide(v.y) / wide(n)) as f32, (wide(v.z) / wide(n)) as f32) } else { Vec3::ZERO };
}

/// port: Ray..ctor(Vector3,Vector3) — `m_Direction.Normalize()`.
#[cover]
pub fn ray(origin: Vec3, direction: Vec3) -> Ray {
    let mut d = direction;
    normalize(&mut d);
    Ray { origin, direction: d }
}

/// port: Ray.get_origin
#[cover]
pub fn ray_origin(r: Ray) -> Vec3 {
    r.origin
}

/// port: Ray.get_direction
#[cover]
pub fn ray_direction(r: Ray) -> Vec3 {
    r.direction
}

/// port: Ray.set_origin
#[cover]
pub fn set_ray_origin(r: &mut Ray, value: Vec3) {
    r.origin = value;
}

/// port: Ray.set_direction — normalized, as the constructor does.
#[cover]
pub fn set_ray_direction(r: &mut Ray, value: Vec3) {
    r.direction = value;
    normalize(&mut r.direction);
}

/// port: Ray.GetPoint — `origin + direction * distance` per component, one rounding each.
#[cover]
pub fn ray_get_point(r: Ray, distance: f32) -> Vec3 {
    let p = |o: f32, d: f32| (wide(o) + wide(d) * wide(distance)) as f32;
    v3(p(r.origin.x, r.direction.x), p(r.origin.y, r.direction.y), p(r.origin.z, r.direction.z))
}

/// port: Bounds..ctor(Vector3,Vector3) — extents are half the size.
#[cover]
pub fn bounds(center: Vec3, size: Vec3) -> Bounds {
    Bounds { center, extents: v3(size.x * 0.5, size.y * 0.5, size.z * 0.5) }
}

/// port: Bounds.get_center
#[cover]
pub fn bounds_center(b: Bounds) -> Vec3 {
    b.center
}

/// port: Bounds.get_extents
#[cover]
pub fn bounds_extents(b: Bounds) -> Vec3 {
    b.extents
}

/// port: Bounds.get_size
#[cover]
pub fn bounds_size(b: Bounds) -> Vec3 {
    v3(b.extents.x * 2.0, b.extents.y * 2.0, b.extents.z * 2.0)
}

/// port: Bounds.get_min
#[cover]
pub fn bounds_min(b: Bounds) -> Vec3 {
    v3(b.center.x - b.extents.x, b.center.y - b.extents.y, b.center.z - b.extents.z)
}

/// port: Bounds.get_max
#[cover]
pub fn bounds_max(b: Bounds) -> Vec3 {
    v3(b.center.x + b.extents.x, b.center.y + b.extents.y, b.center.z + b.extents.z)
}

/// port: Bounds.set_center
#[cover]
pub fn set_bounds_center(b: &mut Bounds, value: Vec3) {
    b.center = value;
}

/// port: Bounds.set_extents
#[cover]
pub fn set_bounds_extents(b: &mut Bounds, value: Vec3) {
    b.extents = value;
}

/// port: Bounds.set_size
#[cover]
pub fn set_bounds_size(b: &mut Bounds, value: Vec3) {
    b.extents = v3(value.x * 0.5, value.y * 0.5, value.z * 0.5);
}

/// port: Bounds.SetMinMax(Vector3,Vector3) — extents first, then the center from the stored extents.
#[cover]
pub fn bounds_set_min_max(b: &mut Bounds, min: Vec3, max: Vec3) {
    let e = |lo: f32, hi: f32| ((wide(hi) - wide(lo)) * 0.5) as f32;
    b.extents = v3(e(min.x, max.x), e(min.y, max.y), e(min.z, max.z));
    b.center = v3(min.x + b.extents.x, min.y + b.extents.y, min.z + b.extents.z);
}

/// port: Bounds.set_min — `SetMinMax(value, max)`.
#[cover]
pub fn set_bounds_min(b: &mut Bounds, value: Vec3) {
    let hi = bounds_max(*b);
    bounds_set_min_max(b, value, hi);
}

/// port: Bounds.set_max — `SetMinMax(min, value)`.
#[cover]
pub fn set_bounds_max(b: &mut Bounds, value: Vec3) {
    let lo = bounds_min(*b);
    bounds_set_min_max(b, lo, value);
}

/// port: Bounds.Expand(float) — `amount *= 0.5f` rounds at the parameter store.
#[cover]
pub fn bounds_expand(b: &mut Bounds, amount: f32) {
    let a = amount * 0.5;
    b.extents = v3(b.extents.x + a, b.extents.y + a, b.extents.z + a);
}

/// port: Bounds.Expand(Vector3)
#[cover]
pub fn bounds_expand_v(b: &mut Bounds, amount: Vec3) {
    let e = |x: f32, a: f32| (wide(x) + wide(a) * 0.5) as f32;
    b.extents = v3(e(b.extents.x, amount.x), e(b.extents.y, amount.y), e(b.extents.z, amount.z));
}

/// port: Bounds.ClosestPoint(Vector3) — native `CalculateClosestPoint`: per-axis clamp of `point - center`
/// to ±extents, re-centred; a point inside (zero squared distance) comes back unchanged
/// [inferred from Unity's reference source; checked on the deep-sea exit capture, not in the oracle].
#[cover]
pub fn bounds_closest_point(b: Bounds, point: Vec3) -> Vec3 {
    let d = [point.x - b.center.x, point.y - b.center.y, point.z - b.center.z];
    let e = [b.extents.x, b.extents.y, b.extents.z];
    let mut k = d;
    let mut sqr = 0.0f32;
    for i in 0..3 {
        if k[i] < -e[i] {
            let delta = k[i] + e[i];
            sqr += delta * delta;
            k[i] = -e[i];
        } else if k[i] > e[i] {
            let delta = k[i] - e[i];
            sqr += delta * delta;
            k[i] = e[i];
        }
    }
    if sqr == 0.0 { point } else { v3(k[0] + b.center.x, k[1] + b.center.y, k[2] + b.center.z) }
}

/// port: Bounds.Intersects(Bounds) — closed intervals on each axis (NaN never intersects).
#[cover]
pub fn bounds_intersects(a: Bounds, b: Bounds) -> bool {
    let (amin, amax, bmin, bmax) = (bounds_min(a), bounds_max(a), bounds_min(b), bounds_max(b));
    amin.x <= bmax.x && amax.x >= bmin.x && amin.y <= bmax.y && amax.y >= bmin.y && amin.z <= bmax.z && amax.z >= bmin.z
}
