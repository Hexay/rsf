//! Plain f32 vector, quaternion and box types. Every operation rounds once per f32 op, which is
//! what native (C++/PhysX) code does; Mono's widened spellings live in `vanilla`.

use std::ops::{Add, Mul, Neg, Sub};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    pub const ZERO: Vec3 = v3(0.0, 0.0, 0.0);
    pub const ONE: Vec3 = v3(1.0, 1.0, 1.0);
    pub const UP: Vec3 = v3(0.0, 1.0, 0.0);

    /// `(x*x' + y*y') + z*z'`, left to right.
    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Vec3) -> Vec3 {
        v3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    /// Zero, not NaN, for a vector too short to have a direction.
    pub fn normalize_or_zero(self) -> Vec3 {
        let len = self.length();
        if len > 1e-20 {
            self * (1.0 / len)
        } else {
            Vec3::ZERO
        }
    }

    pub fn mul_elem(self, o: Vec3) -> Vec3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }

    pub fn min(self, o: Vec3) -> Vec3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }

    pub fn max(self, o: Vec3) -> Vec3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }

    pub fn abs(self) -> Vec3 {
        v3(self.x.abs(), self.y.abs(), self.z.abs())
    }

    pub fn max_element(self) -> f32 {
        self.x.max(self.y).max(self.z)
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn axis(self, i: usize) -> f32 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, s: f32) -> Vec3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        v3(-self.x, -self.y, -self.z)
    }
}

// repr(C): step::val logs its raw bytes as x,y,z,w (math/step.rs)
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

pub const fn quat(x: f32, y: f32, z: f32, w: f32) -> Quat {
    Quat { x, y, z, w }
}

impl Default for Quat {
    fn default() -> Self {
        Quat::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Quat = quat(0.0, 0.0, 0.0, 1.0);

    pub fn conjugate(self) -> Quat {
        quat(-self.x, -self.y, -self.z, self.w)
    }

    /// Unity's native `RotateVectorByQuat`, per-op f32.
    pub fn rotate(self, p: Vec3) -> Vec3 {
        let (nx, ny, nz) = (self.x * 2.0, self.y * 2.0, self.z * 2.0);
        let (xx, yy, zz) = (self.x * nx, self.y * ny, self.z * nz);
        let (xy, xz, yz) = (self.x * ny, self.x * nz, self.y * nz);
        let (wx, wy, wz) = (self.w * nx, self.w * ny, self.w * nz);
        v3(
            (1.0 - (yy + zz)) * p.x + (xy - wz) * p.y + (xz + wy) * p.z,
            (xy + wz) * p.x + (1.0 - (xx + zz)) * p.y + (yz - wx) * p.z,
            (xz - wy) * p.x + (yz + wx) * p.y + (1.0 - (xx + yy)) * p.z,
        )
    }

    pub fn rotate_inv(self, p: Vec3) -> Vec3 {
        self.conjugate().rotate(p)
    }

    /// The quaternion product in per-op f32 (`EulerToQuaternion`'s; a Transform hierarchy is
    /// `unity::mul_hierarchy`).
    pub fn mul_native(self, b: Quat) -> Quat {
        let a = self;
        quat(
            a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
            a.w * b.y + a.y * b.w + a.z * b.x - a.x * b.z,
            a.w * b.z + a.z * b.w + a.x * b.y - a.y * b.x,
            a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
        )
    }

    pub fn normalized(self) -> Quat {
        let m = (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt();
        if m < 1e-20 {
            return Quat::IDENTITY;
        }
        let s = 1.0 / m;
        quat(self.x * s, self.y * s, self.z * s, self.w * s)
    }
}

/// Axis-aligned box. `EMPTY` has inverted bounds so any `grow` replaces it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub const EMPTY: Aabb = Aabb {
        min: v3(f32::INFINITY, f32::INFINITY, f32::INFINITY),
        max: v3(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY),
    };

    pub fn new(min: Vec3, max: Vec3) -> Aabb {
        Aabb { min, max }
    }

    pub fn from_center_half(center: Vec3, half: Vec3) -> Aabb {
        Aabb {
            min: center - half,
            max: center + half,
        }
    }

    pub fn of_points(points: impl IntoIterator<Item = Vec3>) -> Aabb {
        points.into_iter().fold(Aabb::EMPTY, Aabb::grow)
    }

    pub fn grow(self, p: Vec3) -> Aabb {
        Aabb {
            min: self.min.min(p),
            max: self.max.max(p),
        }
    }

    pub fn union(self, o: Aabb) -> Aabb {
        Aabb {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }

    pub fn expand(self, r: f32) -> Aabb {
        let d = v3(r, r, r);
        Aabb {
            min: self.min - d,
            max: self.max + d,
        }
    }

    pub fn is_empty(&self) -> bool {
        !(self.min.x <= self.max.x && self.min.y <= self.max.y && self.min.z <= self.max.z)
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn extent(&self) -> Vec3 {
        self.max - self.min
    }

    pub fn intersects(&self, o: &Aabb) -> bool {
        self.min.x <= o.max.x
            && self.max.x >= o.min.x
            && self.min.y <= o.max.y
            && self.max.y >= o.min.y
            && self.min.z <= o.max.z
            && self.max.z >= o.min.z
    }

    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    /// Slab test: the entry parameter of the ray within `[0, t_max]`, if it reaches the box.
    pub fn ray_entry(&self, origin: Vec3, inv_dir: Vec3, t_max: f32) -> Option<f32> {
        let mut t0 = 0.0f32;
        let mut t1 = t_max;
        for a in 0..3 {
            let (o, inv) = (origin.axis(a), inv_dir.axis(a));
            let (lo, hi) = (self.min.axis(a), self.max.axis(a));
            if inv.is_infinite() {
                // Parallel to this slab: inside it or never.
                if o < lo || o > hi {
                    return None;
                }
                continue;
            }
            let (mut near, mut far) = ((lo - o) * inv, (hi - o) * inv);
            if near > far {
                std::mem::swap(&mut near, &mut far);
            }
            t0 = t0.max(near);
            t1 = t1.min(far);
            if t0 > t1 {
                return None;
            }
        }
        Some(t0)
    }
}

/// `1/d` per axis; a zero component becomes an infinity [`Aabb::ray_entry`] treats as parallel.
pub fn inverse_dir(d: Vec3) -> Vec3 {
    let inv = |c: f32| if c == 0.0 { f32::INFINITY } else { 1.0 / c };
    v3(inv(d.x), inv(d.y), inv(d.z))
}
