//! `unity`'s Vector3/Quaternion ops on the breadth crates' `[f32; 3]` / `[f32; 4]` (x, y, z, w).

use rsf_physics::{Quat, Vec3, quat, v3};

use crate::unity;

pub type V3 = [f32; 3];
pub type Q4 = [f32; 4];

pub fn vec3(v: V3) -> Vec3 {
    v3(v[0], v[1], v[2])
}

pub fn arr(v: Vec3) -> V3 {
    [v.x, v.y, v.z]
}

pub fn quat4(q: Q4) -> Quat {
    quat(q[0], q[1], q[2], q[3])
}

pub fn arr4(q: Quat) -> Q4 {
    [q.x, q.y, q.z, q.w]
}

/// `Vector3.Dot`
pub fn dot(a: V3, b: V3) -> f32 {
    unity::dot_v(vec3(a), vec3(b))
}

/// `Vector3.magnitude`
pub fn magnitude(v: V3) -> f32 {
    unity::magnitude(vec3(v))
}

/// `Vector3.sqrMagnitude`
pub fn sqr_magnitude(v: V3) -> f32 {
    unity::sqr_magnitude(vec3(v))
}

/// `Vector3.normalized`
pub fn normalized(v: V3) -> V3 {
    arr(unity::normalized_v(vec3(v)))
}

/// `Vector3.Cross`
pub fn cross(a: V3, b: V3) -> V3 {
    arr(unity::cross_v(vec3(a), vec3(b)))
}

/// `Vector3.Angle` (degrees)
pub fn angle(from: V3, to: V3) -> f32 {
    unity::angle_v(vec3(from), vec3(to))
}

/// `Vector3.operator ==`
pub fn eq(a: V3, b: V3) -> bool {
    unity::eq_v(vec3(a), vec3(b))
}

/// `Vector3 + Vector3`
pub fn add(a: V3, b: V3) -> V3 {
    arr(unity::add_v(vec3(a), vec3(b)))
}

/// `Vector3 - Vector3`
pub fn sub(a: V3, b: V3) -> V3 {
    arr(unity::sub_v(vec3(a), vec3(b)))
}

/// `Vector3 * float`
pub fn scale(a: V3, d: f32) -> V3 {
    arr(unity::scale_v(vec3(a), d))
}

/// `Vector3 / float`
pub fn div(a: V3, d: f32) -> V3 {
    arr(unity::div_v(vec3(a), d))
}

/// `Vector3.Distance`
pub fn distance(a: V3, b: V3) -> f32 {
    unity::distance_v(vec3(a), vec3(b))
}

/// `Vector3Ex.Distance2D`
pub fn distance_2d(a: V3, b: V3) -> f32 {
    unity::distance_2d(vec3(a), vec3(b))
}

/// `Vector3.Lerp`
pub fn lerp(a: V3, b: V3, t: f32) -> V3 {
    arr(unity::lerp_v(vec3(a), vec3(b), t))
}

/// `Vector3.ProjectOnPlane`
pub fn project_on_plane(v: V3, normal: V3) -> V3 {
    arr(unity::project_on_plane(vec3(v), vec3(normal)))
}

/// `Vector3.Project`
pub fn project(v: V3, normal: V3) -> V3 {
    arr(unity::project(vec3(v), vec3(normal)))
}

/// `Vector3.ClampMagnitude`
pub fn clamp_magnitude(v: V3, max: f32) -> V3 {
    arr(unity::clamp_magnitude(vec3(v), max))
}

/// `Vector3.MoveTowards`
pub fn move_towards(current: V3, target: V3, max_delta: f32) -> V3 {
    arr(unity::move_towards_v(vec3(current), vec3(target), max_delta))
}

/// `new Plane(a, b, c)`: (normal, distance)
pub fn plane3(a: V3, b: V3, c: V3) -> (V3, f32) {
    let (n, d) = unity::plane3(vec3(a), vec3(b), vec3(c));
    (arr(n), d)
}

/// `Vector3.Equals(Vector3)` (exact; `EqualityComparer<Vector3>.Default`)
pub fn equals(a: V3, b: V3) -> bool {
    unity::equals_v(vec3(a), vec3(b))
}

/// `Quaternion * Vector3` (managed)
pub fn rotate(q: Q4, v: V3) -> V3 {
    arr(unity::rotate(quat4(q), vec3(v)))
}

/// `Quaternion * Quaternion`
pub fn mul(a: Q4, b: Q4) -> Q4 {
    arr4(unity::mul(quat4(a), quat4(b)))
}

/// `Quaternion.operator ==`
pub fn quat_eq(a: Q4, b: Q4) -> bool {
    unity::eq(quat4(a), quat4(b))
}

/// `Quaternion.Angle` (degrees)
pub fn quat_angle(a: Q4, b: Q4) -> f32 {
    unity::angle(quat4(a), quat4(b))
}
