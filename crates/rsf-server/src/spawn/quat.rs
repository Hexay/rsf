//! Unity's `Quaternion`/`Vector3` on spawn's `Vec3`: thin wrappers over rsf-unity's bit-exact ports.

use std::ops::Mul;

use rsf_unity::unity as u;

use crate::math::Vec3;

fn p(v: Vec3) -> rsf_physics::Vec3 {
    v.into()
}

pub(crate) fn add(a: Vec3, b: Vec3) -> Vec3 {
    u::add_v(p(a), p(b)).into()
}

pub(crate) fn scale(a: Vec3, s: f32) -> Vec3 {
    u::scale_v(p(a), s).into()
}

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    u::dot_v(p(a), p(b))
}

pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    u::cross_v(p(a), p(b)).into()
}

/// `Vector3.Lerp` (clamped).
pub(crate) fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    u::lerp_v(p(a), p(b), t).into()
}

/// `Vector3.normalized`.
pub fn normalize(a: Vec3) -> Vec3 {
    u::normalized_v(p(a)).into()
}

/// `Vector3 ==`.
pub(crate) fn approx_eq(a: Vec3, b: Vec3) -> bool {
    u::eq_v(p(a), p(b))
}

pub const UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);
pub const FORWARD: Vec3 = Vec3::new(0.0, 0.0, 1.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl From<rsf_physics::Quat> for Quat {
    fn from(q: rsf_physics::Quat) -> Self {
        Self { x: q.x, y: q.y, z: q.z, w: q.w }
    }
}

impl From<Quat> for rsf_physics::Quat {
    fn from(q: Quat) -> Self {
        rsf_physics::quat(q.x, q.y, q.z, q.w)
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    /// `Quaternion.Euler`.
    pub fn euler(deg: Vec3) -> Self {
        u::euler(p(deg)).into()
    }

    /// `Quaternion.AngleAxis`.
    pub fn angle_axis(deg: f32, axis: Vec3) -> Self {
        u::angle_axis(deg, p(axis)).into()
    }

    /// `Quaternion.Inverse`.
    pub fn inverse(self) -> Self {
        u::inverse(self.into()).into()
    }

    /// `Quaternion.LookRotation(forward, up)`.
    pub fn look_rotation(forward: Vec3, up: Vec3) -> Self {
        u::look_rotation(p(forward), p(up)).into()
    }

    /// `QuaternionEx.LookRotationForcedUp`.
    pub fn look_rotation_forced_up(forward: Vec3, up: Vec3) -> Self {
        crate::math::rot::look_rotation_forced_up(p(forward), p(up)).into()
    }

    /// `Quaternion.eulerAngles`.
    pub fn to_euler(self) -> Vec3 {
        u::euler_angles(self.into()).into()
    }
}

impl Mul for Quat {
    type Output = Quat;

    fn mul(self, o: Quat) -> Quat {
        u::mul(self.into(), o.into()).into()
    }
}

impl Mul<Vec3> for Quat {
    type Output = Vec3;

    fn mul(self, v: Vec3) -> Vec3 {
        u::rotate(self.into(), p(v)).into()
    }
}
