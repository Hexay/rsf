//! Unity's `Quaternion` (left-handed, Euler order ZXY, degrees) as far as spawning needs it.

use std::ops::Mul;

use crate::math::Vec3;

pub(crate) fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x + b.x, a.y + b.y, a.z + b.z)
}

pub(crate) fn scale(a: Vec3, s: f32) -> Vec3 {
    Vec3::new(a.x * s, a.y * s, a.z * s)
}

pub(crate) fn dot(a: Vec3, b: Vec3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

/// `Vector3.Lerp` (clamped).
pub(crate) fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    let t = t.clamp(0.0, 1.0);
    add(a, scale(add(b, scale(a, -1.0)), t))
}

/// `Vector3.normalized`: zero below Unity's 1e-5 magnitude cutoff.
pub(crate) fn normalize(a: Vec3) -> Vec3 {
    let m = dot(a, a).sqrt();
    if m > 1e-5 {
        scale(a, 1.0 / m)
    } else {
        Vec3::ZERO
    }
}

/// `Vector3 ==`: within 1e-5 per Unity's squared-distance test.
pub(crate) fn approx_eq(a: Vec3, b: Vec3) -> bool {
    let d = add(a, scale(b, -1.0));
    dot(d, d) < 1e-10
}

pub(crate) const UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);
pub(crate) const FORWARD: Vec3 = Vec3::new(0.0, 0.0, 1.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Quat {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    /// `Quaternion.Euler`: rotate about z, then x, then y.
    pub fn euler(deg: Vec3) -> Self {
        let half = |d: f32| (d.to_radians() * 0.5).sin_cos();
        let (sx, cx) = half(deg.x);
        let (sy, cy) = half(deg.y);
        let (sz, cz) = half(deg.z);
        let qx = Self {
            x: sx,
            y: 0.0,
            z: 0.0,
            w: cx,
        };
        let qy = Self {
            x: 0.0,
            y: sy,
            z: 0.0,
            w: cy,
        };
        let qz = Self {
            x: 0.0,
            y: 0.0,
            z: sz,
            w: cz,
        };
        qy * qx * qz
    }

    /// `Quaternion.AngleAxis`.
    pub fn angle_axis(deg: f32, axis: Vec3) -> Self {
        let a = normalize(axis);
        let (s, c) = (deg.to_radians() * 0.5).sin_cos();
        Self {
            x: a.x * s,
            y: a.y * s,
            z: a.z * s,
            w: c,
        }
    }

    pub fn inverse(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            z: -self.z,
            w: self.w,
        }
    }

    /// `Quaternion.LookRotation(forward, up)`; forward parallel to up pitches straight up/down.
    pub fn look_rotation(forward: Vec3, up: Vec3) -> Self {
        let f = normalize(forward);
        if f == Vec3::ZERO {
            return Self::IDENTITY;
        }
        let mut r = normalize(cross(up, f));
        if r == Vec3::ZERO {
            r = normalize(cross(Vec3::new(0.0, 0.0, -f.y.signum()), f));
        }
        let u = cross(f, r);
        from_basis(r, u, f)
    }

    /// port: QuaternionEx.LookRotationForcedUp(Vector3,Vector3)
    #[crate::probe::hit]
    pub fn look_rotation_forced_up(forward: Vec3, up: Vec3) -> Self {
        if approx_eq(forward, up) {
            return Self::look_rotation(up, UP);
        }
        let rhs = cross(forward, up);
        Self::look_rotation(cross(up, rhs), up)
    }

    /// `Quaternion.eulerAngles`: degrees, each in `[0, 360)`.
    pub fn to_euler(self) -> Vec3 {
        let Self { x, y, z, w } = self;
        let m12 = 2.0 * (y * z - w * x);
        let sin_x = (-m12).clamp(-1.0, 1.0);
        let ex = sin_x.asin();
        let (ey, ez) = if sin_x.abs() < 0.9999 {
            let m02 = 2.0 * (x * z + w * y);
            let m22 = 1.0 - 2.0 * (x * x + y * y);
            let m10 = 2.0 * (x * y + w * z);
            let m11 = 1.0 - 2.0 * (x * x + z * z);
            (m02.atan2(m22), m10.atan2(m11))
        } else {
            let m20 = 2.0 * (x * z - w * y);
            let m00 = 1.0 - 2.0 * (y * y + z * z);
            ((-m20).atan2(m00), 0.0)
        };
        // Unity's MakePositive: only below −0.0057° flips (a placed quarry's x = −2.5e-6 stays).
        let wrap = |r: f32| {
            let a = r.to_degrees();
            if a < -0.005729578 {
                a + 360.0
            } else if a > 359.99427 {
                a - 360.0
            } else {
                a
            }
        };
        Vec3::new(wrap(ex), wrap(ey), wrap(ez))
    }
}

/// Rotation whose matrix columns are `r`, `u`, `f`.
fn from_basis(r: Vec3, u: Vec3, f: Vec3) -> Quat {
    let (m00, m01, m02) = (r.x, u.x, f.x);
    let (m10, m11, m12) = (r.y, u.y, f.y);
    let (m20, m21, m22) = (r.z, u.z, f.z);
    let trace = m00 + m11 + m22;
    if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        Quat {
            x: (m21 - m12) / s,
            y: (m02 - m20) / s,
            z: (m10 - m01) / s,
            w: 0.25 * s,
        }
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        Quat {
            x: 0.25 * s,
            y: (m01 + m10) / s,
            z: (m02 + m20) / s,
            w: (m21 - m12) / s,
        }
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        Quat {
            x: (m01 + m10) / s,
            y: 0.25 * s,
            z: (m12 + m21) / s,
            w: (m02 - m20) / s,
        }
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        Quat {
            x: (m02 + m20) / s,
            y: (m12 + m21) / s,
            z: 0.25 * s,
            w: (m10 - m01) / s,
        }
    }
}

impl Mul for Quat {
    type Output = Quat;

    fn mul(self, o: Quat) -> Quat {
        Quat {
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y + self.y * o.w + self.z * o.x - self.x * o.z,
            z: self.w * o.z + self.z * o.w + self.x * o.y - self.y * o.x,
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
        }
    }
}

impl Mul<Vec3> for Quat {
    type Output = Vec3;

    fn mul(self, v: Vec3) -> Vec3 {
        let q = Vec3::new(self.x, self.y, self.z);
        let t = scale(cross(q, v), 2.0);
        add(add(v, scale(t, self.w)), cross(q, t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3 && (a.z - b.z).abs() < 1e-3
    }

    #[test]
    fn euler_round_trips_and_matches_forward() {
        let e = Vec3::new(30.0, 120.0, 45.0);
        let q = Quat::euler(e);
        assert!(close(q.to_euler(), e), "{:?}", q.to_euler());
        assert!(close(q * FORWARD, Vec3::forward_from_euler(e)));
    }

    #[test]
    fn look_rotation_forced_up_keeps_up() {
        let n = normalize(Vec3::new(0.2, 1.0, -0.1));
        let q = Quat::look_rotation_forced_up(Quat::euler(Vec3::new(0.0, 70.0, 0.0)) * FORWARD, n);
        assert!(close(q * UP, n));
        assert!(dot(q * FORWARD, n).abs() < 1e-4);
        assert!(close(Quat::look_rotation(UP, UP) * FORWARD, UP));
    }
}
