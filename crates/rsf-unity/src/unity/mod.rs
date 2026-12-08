//! UnityEngine `Quaternion`/`Vector3` as the server evaluates them, bit-exact against build
//! 26139947's Linux server (tests/unity.rs, oracle `src/unity_math_cal.json` from the truth
//! dump's `MathOracle`). Managed operators follow Mono's float rule (see `mathf`); internal
//! calls are in `native`, Transform composition in `transform`.

mod generated;
pub mod builtins;
pub mod matrix;
pub mod native;
pub mod native_vec;
pub mod sse;
pub mod structs;
pub mod transform;
pub mod vec;
pub mod vector2;
pub mod wheel;

pub use structs::{Bounds, Matrix4x4, Ray, Vec2};

use rsf_physics::{Quat, Vec3, quat, v3};

use super::mathf;

pub use native::{angle_axis, from_euler_rad, inverse, lerp, lerp_unclamped, look_rotation, slerp, slerp_unclamped, to_euler_rad};
pub use vec::{clamp_magnitude, distance_2d, lerp_unclamped_v, lerp_v, magnitude_xz, project, project_on_plane, reflect_2};

pub const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);

/// port: Vector3.zero
#[cover]
pub fn zero() -> Vec3 {
    v3(0.0, 0.0, 0.0)
}

/// port: Vector3.up
#[cover]
pub fn up() -> Vec3 {
    v3(0.0, 1.0, 0.0)
}

fn wide(v: f32) -> f64 {
    v as f64
}

/// port: Quaternion.Dot
#[cover]
pub fn dot(a: Quat, b: Quat) -> f32 {
    (wide(a.x) * wide(b.x) + wide(a.y) * wide(b.y) + wide(a.z) * wide(b.z) + wide(a.w) * wide(b.w)) as f32
}

/// port: Quaternion.op_Equality
#[cover]
pub fn eq(a: Quat, b: Quat) -> bool {
    dot(a, b) > 0.999999
}

/// port: Quaternion.op_Multiply(Quaternion,Quaternion)
#[cover]
pub fn mul(a: Quat, b: Quat) -> Quat {
    let (ax, ay, az, aw) = (wide(a.x), wide(a.y), wide(a.z), wide(a.w));
    let (bx, by, bz, bw) = (wide(b.x), wide(b.y), wide(b.z), wide(b.w));
    quat(
        (aw * bx + ax * bw + ay * bz - az * by) as f32,
        (aw * by + ay * bw + az * bx - ax * bz) as f32,
        (aw * bz + az * bw + ax * by - ay * bx) as f32,
        (aw * bw - ax * bx - ay * by - az * bz) as f32,
    )
}

/// port: Quaternion.op_Multiply(Quaternion,Vector3)
#[cover]
pub fn rotate(q: Quat, v: Vec3) -> Vec3 {
    rsf_physics::vanilla::rotate_managed(q, v)
}

/// port: Quaternion.Angle
#[cover]
pub fn angle(a: Quat, b: Quat) -> f32 {
    let d = mathf::min(dot(a, b).abs(), 1.0);
    if d > 0.999999 {
        return 0.0;
    }
    let acos = wide(d).acos() as f32;
    (wide(acos) * 2.0 * wide(57.29578)) as f32
}

/// port: Quaternion.RotateTowards — `to` at angle 0, else `SlerpUnclamped` by `min(1, max / angle)`.
#[cover]
pub fn rotate_towards(from: Quat, to: Quat, max_degrees: f32) -> Quat {
    let a = angle(from, to);
    if a == 0.0 {
        return to;
    }
    slerp_unclamped(from, to, mathf::min(1.0, max_degrees / a))
}

/// port: Quaternion.normalized
#[cover]
pub fn normalized(q: Quat) -> Quat {
    let m = wide(dot(q, q)).sqrt() as f32;
    if m < mathf::EPSILON {
        return Quat::IDENTITY;
    }
    quat(q.x / m, q.y / m, q.z / m, q.w / m)
}

/// port: Quaternion.eulerAngles (get): degrees, made positive within −0.0057° of 0/360.
#[cover]
pub fn euler_angles(q: Quat) -> Vec3 {
    let r = to_euler_rad(q);
    let low = -0.005729578f32;
    let high = (360.0 + wide(low)) as f32;
    let positive = |a: f32| {
        if a < low {
            a + 360.0
        } else if a > high {
            a - 360.0
        } else {
            a
        }
    };
    v3(positive(r.x * 57.29578), positive(r.y * 57.29578), positive(r.z * 57.29578))
}

/// port: Quaternion.Euler(Vector3) (degrees)
#[cover]
pub fn euler(degrees: Vec3) -> Quat {
    let k = std::f32::consts::PI / 180.0;
    from_euler_rad(v3(degrees.x * k, degrees.y * k, degrees.z * k))
}

/// port: Mathx.Lerp(Quaternion,Quaternion,float,float)
#[cover]
pub fn mathx_lerp(from: Quat, to: Quat, speed: f32, dt: f32) -> Quat {
    lerp(to, from, mathf::pow(2.0, ((0.0 - wide(speed)) * wide(dt)) as f32))
}

/// port: Mathx.Lerp(Vector3,Vector3,float,float) — `Vector3.Lerp(to, from, 2^(−speed·dt))`.
#[cover]
pub fn mathx_lerp_v(from: Vec3, to: Vec3, speed: f32, dt: f32) -> Vec3 {
    let t = mathf::clamp01(mathf::pow(2.0, ((0.0 - wide(speed)) * wide(dt)) as f32));
    let l = |a: f32, b: f32| (wide(a) + (wide(b) - wide(a)) * wide(t)) as f32;
    v3(l(to.x, from.x), l(to.y, from.y), l(to.z, from.z))
}

/// port: Vector3.magnitude
#[cover]
pub fn magnitude(v: Vec3) -> f32 {
    (wide(v.x) * wide(v.x) + wide(v.y) * wide(v.y) + wide(v.z) * wide(v.z)).sqrt() as f32
}

/// port: Vector3.sqrMagnitude
/// port: Vector3.SqrMagnitude(Vector3)
#[cover]
pub fn sqr_magnitude(v: Vec3) -> f32 {
    (wide(v.x) * wide(v.x) + wide(v.y) * wide(v.y) + wide(v.z) * wide(v.z)) as f32
}

/// port: Vector3.normalized — zero at or below 1e-5.
#[cover]
pub fn normalized_v(v: Vec3) -> Vec3 {
    rsf_physics::math::unity::normalized_managed(v)
}

/// port: Vector3.Dot
#[cover]
pub fn dot_v(a: Vec3, b: Vec3) -> f32 {
    rsf_physics::vanilla::dot_managed(a, b)
}

/// port: Vector3.Angle (degrees)
#[cover]
pub fn angle_v(from: Vec3, to: Vec3) -> f32 {
    let n = (wide(sqr_magnitude(from)) * wide(sqr_magnitude(to))).sqrt() as f32;
    if n < 1e-15 {
        return 0.0;
    }
    let c = mathf::clamp((wide(dot_v(from, to)) / wide(n)) as f32, -1.0, 1.0);
    (wide(wide(c).acos() as f32) * wide(57.29578)) as f32
}

/// port: Vector3.SignedAngle (Mathf.Sign(0) is 1)
#[cover]
pub fn signed_angle_v(from: Vec3, to: Vec3, axis: Vec3) -> f32 {
    let c = rsf_physics::v3(from.y * to.z - from.z * to.y, from.z * to.x - from.x * to.z, from.x * to.y - from.y * to.x);
    let s = axis.x * c.x + axis.y * c.y + axis.z * c.z;
    angle_v(from, to) * if s < 0.0 { -1.0 } else { 1.0 }
}

/// port: Vector3.Cross
#[cover]
pub fn cross_v(a: Vec3, b: Vec3) -> Vec3 {
    let d = |p: f32, q: f32, r: f32, s: f32| (wide(p) * wide(q) - wide(r) * wide(s)) as f32;
    v3(d(a.y, b.z, a.z, b.y), d(a.z, b.x, a.x, b.z), d(a.x, b.y, a.y, b.x))
}

/// port: Vector3.op_Addition — one op per component (f64 then narrowed = the f32 op).
#[cover]
pub fn add_v(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.x + b.x, a.y + b.y, a.z + b.z)
}

/// port: Vector3.op_Subtraction
#[cover]
pub fn sub_v(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.x - b.x, a.y - b.y, a.z - b.z)
}

/// port: Vector3.op_Multiply(Vector3,float)
#[cover]
pub fn scale_v(a: Vec3, d: f32) -> Vec3 {
    v3(a.x * d, a.y * d, a.z * d)
}

/// port: Vector3.op_Division(Vector3,float)
#[cover]
pub fn div_v(a: Vec3, d: f32) -> Vec3 {
    v3(a.x / d, a.y / d, a.z / d)
}

/// port: Vector3.Distance — the deltas are float locals, the sum is wide.
#[cover]
pub fn distance_v(a: Vec3, b: Vec3) -> f32 {
    magnitude(sub_v(a, b))
}

/// port: Vector3.MoveTowards
#[cover]
pub fn move_towards_v(current: Vec3, target: Vec3, max_delta: f32) -> Vec3 {
    let d = sub_v(target, current);
    let sq = sqr_magnitude(d);
    if sq == 0.0 || (max_delta >= 0.0 && wide(sq) <= wide(max_delta) * wide(max_delta)) {
        return target;
    }
    let n = wide(sq).sqrt() as f32;
    let step = |c: f32, x: f32| (wide(c) + wide(x) / wide(n) * wide(max_delta)) as f32;
    v3(step(current.x, d.x), step(current.y, d.y), step(current.z, d.z))
}

/// port: Plane..ctor(Vector3,Vector3,Vector3) — (normal, distance).
#[cover]
pub fn plane3(a: Vec3, b: Vec3, c: Vec3) -> (Vec3, f32) {
    let mut normal = cross_v(sub_v(b, a), sub_v(c, a));
    structs::normalize(&mut normal);
    // the decompile's `0f - Dot` is IL `neg`: a zero dot gives -0 (oracle rows)
    (normal, -dot_v(normal, a))
}

/// port: Vector2.normalized — `Vector2.Normalize(in this)`, on (x, y).
#[cover]
pub fn normalized_2(x: f32, y: f32) -> (f32, f32) {
    let n = (wide(x) * wide(x) + wide(y) * wide(y)).sqrt() as f32;
    if n > 1e-5 { ((wide(x) / wide(n)) as f32, (wide(y) / wide(n)) as f32) } else { (0.0, 0.0) }
}

/// A Matrix4x4's rows 0..2 (`m[r][c]` = `m{r}{c}`); MultiplyPoint3x4/MultiplyVector ignore row 3.
pub type Rows3x4 = [[f32; 4]; 3];

/// port: Matrix4x4.MultiplyPoint3x4
#[cover]
pub fn multiply_point_3x4(m: &Rows3x4, p: Vec3) -> Vec3 {
    let r = |r: &[f32; 4]| (wide(r[0]) * wide(p.x) + wide(r[1]) * wide(p.y) + wide(r[2]) * wide(p.z) + wide(r[3])) as f32;
    v3(r(&m[0]), r(&m[1]), r(&m[2]))
}

/// port: Matrix4x4.MultiplyVector
#[cover]
pub fn multiply_vector(m: &Rows3x4, v: Vec3) -> Vec3 {
    let r = |r: &[f32; 4]| (wide(r[0]) * wide(v.x) + wide(r[1]) * wide(v.y) + wide(r[2]) * wide(v.z)) as f32;
    v3(r(&m[0]), r(&m[1]), r(&m[2]))
}

/// port: Vector3.Equals(Vector3) — exact `==` per component (NaN unequal, ±0 equal); what
/// `EqualityComparer<Vector3>.Default` calls.
#[cover]
pub fn equals_v(a: Vec3, b: Vec3) -> bool {
    a.x == b.x && a.y == b.y && a.z == b.z
}

/// port: Vector3.op_Equality
#[cover]
pub fn eq_v(a: Vec3, b: Vec3) -> bool {
    let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
    ((wide(x) * wide(x) + wide(y) * wide(y) + wide(z) * wide(z)) as f32) < 9.9999994e-11
}
