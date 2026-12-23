//! `Vector3.Slerp` as the Linux player runs it (UnityPlayer.so 0xc11b70, build 26139947): per-op f32 and glibc's
//! `acosf`/`sinf`/`cosf`; the Windows player links another `acosf`. Terrain normals interpolate with it; rsf-unity's
//! `native_vec` holds the engine-facing calls.

use super::vec::{Vec3, v3};

pub const EPSILON: f32 = 1e-5;
/// `0x3f7fff58`: the stored parallel cutoff (`1 - 1e-5` rounded by the compiler).
const PARALLEL: f32 = f32::from_bits(0x3f7f_ff58);

pub fn div(v: Vec3, s: f32) -> Vec3 {
    v3(v.x / s, v.y / s, v.z / s)
}

/// `Matrix3x3f::SetAxisAngle` times `v`: rows summed `(m0·x + m1·y) + m2·z`.
pub fn rotate_axis_angle(axis: Vec3, rad: f32, v: Vec3) -> Vec3 {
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
pub fn ortho_normal(n: Vec3) -> Vec3 {
    if n.z.abs() > std::f32::consts::FRAC_1_SQRT_2 {
        let k = 1.0 / (n.y * n.y + n.z * n.z).sqrt();
        v3(0.0, -n.z * k, n.y * k)
    } else {
        let k = 1.0 / (n.x * n.x + n.y * n.y).sqrt();
        v3(-n.y * k, n.x * k, 0.0)
    }
}

/// `lerp` in the player: `a·(1 - t) + b·t` per lane (Rigidbody interpolation's too).
pub fn lerp_native(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    let k = 1.0 - t;
    v3(a.x * k + b.x * t, a.y * k + b.y * t, a.z * k + b.z * t)
}

/// Near-zero or parallel inputs lerp; otherwise `a` turns about the axis by `acos·t` and takes the lerped magnitude.
pub fn slerp_unclamped(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    let (la, lb) = (a.length(), b.length());
    if EPSILON > la || EPSILON > lb {
        return lerp_native(a, b, t);
    }
    let cos = a.dot(b) / (la * lb);
    if cos > PARALLEL {
        return lerp_native(a, b, t);
    }
    let len = (1.0 - t) * la + lb * t;
    let n = div(a, la);
    let (axis, rad) = if -PARALLEL > cos {
        (ortho_normal(n), t * std::f32::consts::PI)
    } else {
        let c = a.cross(b);
        (div(c, c.length()), cos.acos() * t)
    };
    rotate_axis_angle(axis, rad, n) * len
}

pub fn slerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    slerp_unclamped(a, b, t.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slerp_of_parallel_vectors_is_the_native_lerp() {
        let up = v3(0.0, 1.0, 0.0);
        assert_eq!(slerp(up, up, 0.3), up);
    }

    #[test]
    fn slerp_quarter_turn_halfway_is_the_diagonal() {
        let h = slerp(v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), 0.5);
        let d = std::f32::consts::FRAC_1_SQRT_2;
        assert!((h.x - d).abs() < 1e-6 && (h.y - d).abs() < 1e-6 && h.z.abs() < 1e-6);
    }
}
