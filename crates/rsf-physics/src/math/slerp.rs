//! `Vector3.Slerp` (native `VectorScripting::Slerp`) and the player's statically linked `acosf`,
//! which terrain normals interpolate with.
//!
//! Provenance: copied from rust-seed-reversal `worldgen/src/unity/slerp.rs` (the `Trig::Player`
//! model only) and `worldgen/src/math/crt.rs`; both transcribed from UnityPlayer.dll there.

use super::vec::Vec3;

const EPSILON: f32 = 1e-5;
/// `0x3f7fff58`, the compiler's stored parallel cutoff.
const PARALLEL: f32 = f32::from_bits(0x3f7f_ff58);
const PI_F: f32 = f32::from_bits(0x4049_0fdb);
const ONE_OVER_SQRT2: f32 = f32::from_bits(0x3f35_04f3);

pub fn slerp(from: Vec3, to: Vec3, t: f32) -> Vec3 {
    let t = t.clamp(0.0, 1.0);
    let from_magnitude = magnitude(from);
    let to_magnitude = magnitude(to);
    if from_magnitude < EPSILON || to_magnitude < EPSILON {
        return lerp_native(from, to, t);
    }
    // The y term is summed first, as the disassembly does.
    let dot = ((from.y * to.y + from.x * to.x) + from.z * to.z) / (to_magnitude * from_magnitude);
    if dot > PARALLEL {
        return lerp_native(from, to, t);
    }
    let magnitude_t = (1.0 - t) * from_magnitude + t * to_magnitude;
    let u = Vec3 {
        x: from.x / from_magnitude,
        y: from.y / from_magnitude,
        z: from.z / from_magnitude,
    };
    let (axis, angle) = if dot < -PARALLEL {
        (ortho_normal(u), t * PI_F)
    } else {
        let c = from.cross(to);
        let scale = ((c.y * c.y + c.x * c.x) + c.z * c.z).sqrt();
        (
            Vec3 {
                x: c.x / scale,
                y: c.y / scale,
                z: c.z / scale,
            },
            acos(dot) * t,
        )
    };
    let m = axis_angle_to_matrix(axis, angle);
    Vec3 {
        x: ((m[3] * u.y + m[0] * u.x) + m[6] * u.z) * magnitude_t,
        y: ((m[4] * u.y + m[1] * u.x) + m[7] * u.z) * magnitude_t,
        z: ((m[5] * u.y + m[2] * u.x) + m[8] * u.z) * magnitude_t,
    }
}

/// `AxisAngleToMatrix` — Rodrigues, column-major.
fn axis_angle_to_matrix(axis: Vec3, angle: f32) -> [f32; 9] {
    let (sin, cos) = (angle.sin(), angle.cos());
    let k = 1.0 - cos;
    let (x, y, z) = (axis.x, axis.y, axis.z);
    let (xx, yx, zx) = (x * x, y * x, z * x);
    let (yy, zy, zz) = (y * y, z * y, z * z);
    let (xs, ys, zs) = (x * sin, y * sin, z * sin);
    [
        k * xx + cos,
        k * yx + zs,
        k * zx - ys,
        k * yx - zs,
        k * yy + cos,
        k * zy + xs,
        k * zx + ys,
        k * zy - xs,
        k * zz + cos,
    ]
}

fn magnitude(v: Vec3) -> f32 {
    (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
}

/// Unity's C++ `Lerp` is the weighted form, unlike `Mathf.Lerp`.
fn lerp_native(from: Vec3, to: Vec3, t: f32) -> Vec3 {
    let k = 1.0 - t;
    Vec3 {
        x: t * to.x + k * from.x,
        y: t * to.y + k * from.y,
        z: t * to.z + k * from.z,
    }
}

fn ortho_normal(v: Vec3) -> Vec3 {
    if v.z.abs() > ONE_OVER_SQRT2 {
        let k = 1.0 / (v.y * v.y + v.z * v.z).sqrt();
        Vec3 {
            x: 0.0,
            y: -v.z * k,
            z: v.y * k,
        }
    } else {
        let k = 1.0 / (v.x * v.x + v.y * v.y).sqrt();
        Vec3 {
            x: -v.y * k,
            y: v.x * k,
            z: 0.0,
        }
    }
}

const P4: f32 = f32::from_bits(0xbc5b_3fe1);
const P3: f32 = f32::from_bits(0x3b81_ce6b);
const P2: f32 = f32::from_bits(0x3d67_8bdd);
const P1: f32 = f32::from_bits(0x3e3c_94dc);
const Q1: f32 = f32::from_bits(0x3f8d_6fa5);
const Q0: f32 = f32::from_bits(0x3f56_1f0d);
const HALF_PI_F: f32 = f32::from_bits(0x3fc9_0fdb);
const HALF_PI: f64 = f64::from_bits(0x3ff9_21fb_5444_2d18);
const HALF_PI_TAIL: f64 = f64::from_bits(0x3c91_a626_3314_5c07);
const PI: f64 = f64::from_bits(0x4009_21fb_5444_2d18);

/// The player's `acosf`: fdlibm's shape, its own coefficients, and branch-specific f32/f64 mixing.
pub fn acos(x: f32) -> f32 {
    let bits = x.to_bits();
    let magnitude = bits & 0x7fff_ffff;
    if magnitude > 0x7f80_0000 {
        return x + x;
    }
    let exponent = (bits >> 23) & 0xff;
    if exponent < 0x65 {
        return HALF_PI_F;
    }
    if exponent >= 0x7f {
        return if x == 1.0 {
            0.0
        } else if x == -1.0 {
            PI_F
        } else {
            f32::NAN
        };
    }
    let magnitude = f32::from_bits(magnitude);
    let near_one = exponent >= 0x7e;
    let z = if near_one {
        (1.0 - magnitude) * 0.5
    } else {
        magnitude * magnitude
    };
    let r = ((((P4 - z * P3) * z - P2) * z + P1) * z) / (Q1 - z * Q0);
    if !near_one {
        let correction = HALF_PI_TAIL - (r * x) as f64;
        return (HALF_PI - (x as f64 - correction)) as f32;
    }
    let s = z.sqrt();
    if (bits as i32) < 0 {
        let tail = (r * s) as f64 - HALF_PI_TAIL;
        return (PI - (tail + s as f64) * 2.0) as f32;
    }
    let head = f32::from_bits(s.to_bits() & 0xffff_0000);
    let correction = (z - head * head) / (head + s);
    ((s + s) * r + (correction + correction)) + head * 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    #[test]
    fn acos_endpoints_and_midpoint() {
        assert_eq!(acos(1.0), 0.0);
        assert_eq!(acos(-1.0), PI_F);
        assert!((acos(0.5) - std::f32::consts::FRAC_PI_3).abs() < 1e-6);
    }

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
