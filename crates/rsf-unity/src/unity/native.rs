//! UnityPlayer.so's native quaternion internal calls (`QuaternionScripting::*`), transcribed from
//! build 26139947's Linux player: per-op f32, glibc `sinf`/`cosf`/`asinf`/`atan2f`/`sqrtf` (what
//! Rust's f32 methods call on Linux). Matrices are column-major `[x, y, z]` columns.

use rsf_physics::{Quat, Vec3, quat, v3};

const EPSILON: f32 = 1e-5;

/// `(y*y + x*x) + z*z) + w*w`, the player's SIMD lane order.
fn sqr_magnitude(q: Quat) -> f32 {
    ((q.y * q.y + q.x * q.x) + q.z * q.z) + q.w * q.w
}

fn normalize(q: Quat) -> Quat {
    let m = sqr_magnitude(q).sqrt();
    quat(q.x / m, q.y / m, q.z / m, q.w / m)
}

fn magnitude(v: Vec3) -> f32 {
    (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
}

fn div(v: Vec3, s: f32) -> Vec3 {
    v3(v.x / s, v.y / s, v.z / s)
}

fn get(m: &[Vec3; 3], row: usize, col: usize) -> f32 {
    m[col].axis(row)
}

/// port: Quaternion.LookRotation(Vector3,Vector3) (`QuaternionScripting::LookRotation`): `LookRotationToMatrix`,
/// else a from-to rotation of +Z onto `forward`, else identity.
#[cover]
pub fn look_rotation(forward: Vec3, up: Vec3) -> Quat {
    if let Some(m) = look_rotation_matrix(forward, up) {
        return matrix_to_quaternion(&m);
    }
    let mag = magnitude(forward);
    if mag > EPSILON {
        return matrix_to_quaternion(&from_to_rotation(v3(0.0, 0.0, 1.0), div(forward, mag)));
    }
    Quat::IDENTITY
}

/// port: Quaternion.AngleAxis (`AxisAngleToQuaternionSafe(axis, Deg2Rad(angle))`, UnityPlayer.so
/// 0x7f8080): identity for an axis at or below 1e-6. Bit-exact against the native call on 10⁶
/// random angles and axes.
#[cover]
pub fn angle_axis(degrees: f32, axis: Vec3) -> Quat {
    let mag = magnitude(axis);
    if mag <= 1e-6 {
        return Quat::IDENTITY;
    }
    // gotcha: native Deg2Rad is `(a / 360 + a / 360) * PI`, not `a * (PI / 180)` (ulps apart)
    let turns = degrees / 360.0;
    let half = (turns + turns) * std::f32::consts::PI * 0.5;
    let s = half.sin() / mag;
    quat(s * axis.x, s * axis.y, s * axis.z, half.cos())
}

/// port: Quaternion.FromToRotation (`FromToQuaternionSafe`): identity for a direction shorter than
/// 1e-5; also `Transform.up`'s setter (`FromToRotation(Vector3.up, value)`).
#[cover]
pub fn from_to_rotation_q(from: Vec3, to: Vec3) -> Quat {
    let (fm, tm) = (magnitude(from), magnitude(to));
    if fm < EPSILON || tm < EPSILON {
        return Quat::IDENTITY;
    }
    matrix_to_quaternion(&from_to_rotation(div(from, fm), div(to, tm)))
}

/// `LookRotationToMatrix`: `None` when `forward` or `up × forward` is shorter than 1e-5, or the
/// rebuilt `y` is not unit within 1e-6.
fn look_rotation_matrix(forward: Vec3, up: Vec3) -> Option<[Vec3; 3]> {
    let mag = magnitude(forward);
    if EPSILON > mag {
        return None;
    }
    let z = div(forward, mag);
    let x = up.cross(z);
    let xm = magnitude(x);
    if EPSILON > xm {
        return None;
    }
    let x = div(x, xm);
    let y = z.cross(x);
    let unit = ((y.y * y.y + y.x * y.x) + y.z * y.z) + -1.0;
    (1e-6 >= unit.abs()).then_some([x, y, z])
}

/// `Matrix3x3f::SetFromToRotation(from, to)` for unit vectors.
fn from_to_rotation(from: Vec3, to: Vec3) -> [Vec3; 3] {
    let e = from.dot(to);
    let ew = e as f64;
    if ew > f64::from_bits(0x3fef_fffd_e721_0c00) {
        return [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
    }
    if ew < f64::from_bits(0xbfef_fffd_e721_0c00) {
        return half_turn(from);
    }
    let v = from.cross(to);
    let h = (1.0 - e) / ((v.x * v.x + v.y * v.y) + v.z * v.z);
    let hvx = v.x * h;
    let (hvy, hvz) = (h * v.y, h * v.z);
    [
        v3(e + hvx * v.x, v.z + hvx * v.y, v.z * hvx - v.y),
        v3(hvx * v.y - v.z, e + hvy * v.y, v.x + hvz * v.y),
        v3(v.y + v.z * hvx, hvz * v.y - v.x, hvz * v.z + e),
    ]
}

/// `SetFromToRotation` for opposite vectors: `w⊗w − f⊗f − u⊗u` with `u ⟂ from`, `w = u × from`.
fn half_turn(f: Vec3) -> [Vec3; 3] {
    let (ux, u) = if 1e-6 > f.y * f.y + (f.z * f.z + 0.0) {
        (-f.z, (0.0, f.x))
    } else {
        (0.0, (f.z, -f.y))
    };
    let inv = 1.0 / ((ux * ux + u.0 * u.0) + u.1 * u.1).sqrt();
    let u = v3(ux * inv, u.0 * inv, u.1 * inv);
    let w = u.cross(f);
    let at = |r: usize, c: usize| (w.axis(r) * w.axis(c) - f.axis(r) * f.axis(c)) - u.axis(r) * u.axis(c);
    [v3(at(0, 0), at(1, 0), at(2, 0)), v3(at(0, 1), at(1, 1), at(2, 1)), v3(at(0, 2), at(1, 2), at(2, 2))]
}

/// `MatrixToQuaternion` (Shoemake), normalized.
pub(super) fn matrix_to_quaternion(m: &[Vec3; 3]) -> Quat {
    let trace = (get(m, 0, 0) + get(m, 1, 1)) + get(m, 2, 2);
    if trace > 0.0 {
        let root = (trace + 1.0).sqrt();
        let w = root * 0.5;
        let root = 0.5 / root;
        return normalize(quat(
            (get(m, 2, 1) - get(m, 1, 2)) * root,
            (get(m, 0, 2) - get(m, 2, 0)) * root,
            (get(m, 1, 0) - get(m, 0, 1)) * root,
            w,
        ));
    }
    let mut i = usize::from(get(m, 1, 1) > get(m, 0, 0));
    if get(m, 2, 2) > get(m, i, i) {
        i = 2;
    }
    let j = [1, 2, 0][i];
    let k = [1, 2, 0][j];
    let root = ((get(m, i, i) - get(m, j, j)) - get(m, k, k) + 1.0).sqrt();
    let mut q = [0.0f32; 4];
    q[i] = root * 0.5;
    let root = 0.5 / root;
    q[3] = (get(m, k, j) - get(m, j, k)) * root;
    q[j] = (get(m, j, i) + get(m, i, j)) * root;
    q[k] = (get(m, k, i) + get(m, i, k)) * root;
    normalize(quat(q[0], q[1], q[2], q[3]))
}

/// port: Quaternion.Internal_ToEulerRad (`QuaternionScripting::ToEuler`): the normalized
/// quaternion's ZXY angles (math `quatToEuler`, order 4), radians.
#[cover]
pub fn to_euler_rad(q: Quat) -> Vec3 {
    let m = sqr_magnitude(q).sqrt();
    let q = if EPSILON > m { Quat::IDENTITY } else { quat(q.x / m, q.y / m, q.z / m, q.w / m) };
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    let (xx, xy, xz, xw) = (x * x, x * y, x * z, x * w);
    let (yy, yz, yw) = (y * y, y * z, y * w);
    let (zz, zw, ww) = (z * z, z * w, w * w);
    let s = yz - xw;
    let ex = -asin_clamped(s + s);
    // 0x3effffde: just under 1/2, the gimbal cutoff.
    if f32::from_bits(0x3eff_ffde) > s.abs() {
        let (a, b) = (xz + yw, xy + zw);
        let ey = (a + a).atan2(((zz - xx) - yy) + ww);
        let ez = (b + b).atan2(((yy - zz) - xx) + ww);
        return v3(ex, ey, ez);
    }
    let (a, b, c, d) = (xy + zw, xw - yz, xy - zw, yz + xw);
    v3(ex, (b * c + a * d).atan2(d * b - c * a), 0.0)
}

/// `asinf` of `v` clamped to [−1, 1] by SSE `minss`/`cmpltss` (NaN passes through).
fn asin_clamped(v: f32) -> f32 {
    let hi = if 1.0 < v { 1.0 } else { v };
    let c = if v < -1.0 { -1.0 } else { hi };
    c.asin()
}

/// port: Quaternion.Internal_FromEulerRad (`EulerToQuaternion`, ZXY).
#[cover]
pub fn from_euler_rad(e: Vec3) -> Quat {
    rsf_physics::math::unity::euler_to_quaternion(e.x, e.y, e.z)
}

/// port: Quaternion.Inverse — the conjugate.
#[cover]
pub fn inverse(q: Quat) -> Quat {
    q.conjugate()
}

/// `t` clamped by `minss`/`cmpltss`: NaN passes through, as with `f32::clamp`.
fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

fn dot(a: Quat, b: Quat) -> f32 {
    ((a.y * b.y + a.x * b.x) + a.z * b.z) + a.w * b.w
}

/// port: Quaternion.Lerp — `t` clamped; the nearer of `b`/−`b`, normalized.
#[cover]
pub fn lerp(a: Quat, b: Quat, t: f32) -> Quat {
    lerp_unclamped(a, b, clamp01(t))
}

/// port: Quaternion.LerpUnclamped
#[cover]
pub fn lerp_unclamped(a: Quat, b: Quat, t: f32) -> Quat {
    let b = if 0.0 > dot(a, b) { quat(-b.x, -b.y, -b.z, -b.w) } else { b };
    normalize(quat(
        (b.x - a.x) * t + a.x,
        (b.y - a.y) * t + a.y,
        (b.z - a.z) * t + a.z,
        (b.w - a.w) * t + a.w,
    ))
}

/// port: Quaternion.Slerp — `t` clamped.
#[cover]
pub fn slerp(a: Quat, b: Quat, t: f32) -> Quat {
    slerp_unclamped(a, b, clamp01(t))
}

/// port: Quaternion.SlerpUnclamped
#[cover]
pub fn slerp_unclamped(a: Quat, b: Quat, t: f32) -> Quat {
    let mut d = dot(a, b);
    let b = if d < 0.0 {
        d = -d;
        quat(-b.x, -b.y, -b.z, -b.w)
    } else {
        b
    };
    if d >= 0.95 || d.is_nan() {
        return lerp_unclamped(a, b, t);
    }
    let angle = d.acos();
    let div = 1.0 / angle.sin();
    let st = (angle * t).sin();
    let so = (angle * (1.0 - t)).sin();
    quat(
        (a.x * so + b.x * st) * div,
        (a.y * so + b.y * st) * div,
        (a.z * so + b.z * st) * div,
        (a.w * so + b.w * st) * div,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // UnityPlayer.so 0x7f8080 on (deg, Vector3.up): rows `a * (PI / 180)` missed by an ulp
    #[test]
    fn angle_axis_native_rows() {
        let rows: [(u32, [u32; 4]); 3] = [
            (0xc1cd68af, [0x80000000, 0xbe638766, 0x80000000, 0x3f7999bb]),
            (0xc2305186, [0x80000000, 0xbec020dc, 0x80000000, 0x3f6d4ad9]),
            (0x42328a98, [0x00000000, 0x3ec26d7c, 0x00000000, 0x3f6cd2df]),
        ];
        for (deg, want) in rows {
            let q = angle_axis(f32::from_bits(deg), v3(0.0, 1.0, 0.0));
            assert_eq!([q.x.to_bits(), q.y.to_bits(), q.z.to_bits(), q.w.to_bits()], want, "deg {deg:08x}");
        }
    }
}
