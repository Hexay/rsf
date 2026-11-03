//! A `Copy` vector for sim state; the generated proto `Vector3` is not `Copy`. Rotations: `rot`.

pub mod curve;
pub mod dotnet_sort;
pub mod mathf;
pub mod rot;
pub mod unity;
#[cfg(test)]
mod unity_tests;

use rsf_proto::generated::unityengine::Vector3;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn proto(self) -> Vector3 {
        Vector3 {
            x: self.x,
            y: self.y,
            z: self.z,
        }
    }

    pub fn from_proto(v: &Vector3) -> Self {
        Self::new(v.x, v.y, v.z)
    }

    /// `Mathf.FloatToHalf` per component (`TreeManager.Vec3ToProtoHalf3`).
    pub fn half3(self) -> (u16, u16, u16) {
        (
            float_to_half(self.x),
            float_to_half(self.y),
            float_to_half(self.z),
        )
    }

    /// `Quaternion.Euler(angles) * Vector3.forward`, Unity's ZXY order; degrees in.
    pub fn forward_from_euler(angles: Self) -> Self {
        let (pitch, yaw) = (angles.x.to_radians(), angles.y.to_radians());
        Self::new(
            yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        )
    }
}

/// IEEE 754 binary16, ties away from zero as Unity's `Mathf.FloatToHalf` (not ties-to-even:
/// tree 2216 of out/tap/m2-vanilla, tests::vanilla_world).
pub fn float_to_half(f: f32) -> u16 {
    let bits = f.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if mant != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = mant | 0x80_0000;
        let shift = (14 - e) as u32;
        let half = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let mid = 1 << (shift - 1);
        let round = u32::from(rem >= mid);
        return sign | (half + round) as u16;
    }
    let half = ((e as u32) << 10) | (mant >> 13);
    let rem = mant & 0x1fff;
    let round = u32::from(rem >= 0x1000);
    sign | (half + round) as u16
}
