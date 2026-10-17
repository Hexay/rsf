//! A `Copy` vector for sim state; the generated proto `Vector3` is not `Copy`.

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
