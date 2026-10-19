//! `OBB` (Rust.Global): construction, `ClosestPoint`, `Contains`, `Distance`, `SqrDistance`,
//! `Trace`, `Intersects`.

use super::{dot_managed, rotate_managed, sqr_magnitude_managed};
use crate::math::{Quat, Vec3, v3};

const RIGHT: Vec3 = v3(1.0, 0.0, 0.0);
const UP: Vec3 = v3(0.0, 1.0, 0.0);
const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);

/// `UnityEngine.Bounds`, held as centre and extents.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub center: Vec3,
    pub extents: Vec3,
}

impl Bounds {
    /// `new Bounds(center, size)` stores `size * 0.5f`.
    pub fn from_size(center: Vec3, size: Vec3) -> Bounds {
        Bounds {
            center,
            extents: size * 0.5,
        }
    }
}

/// Field order is the native layout; GJK reads only `position`..`up`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obb {
    pub rotation: Quat,
    pub position: Vec3,
    pub extents: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub reject: f32,
}

impl Obb {
    /// `OBB(Vector3 position, Vector3 scale, Quaternion rotation, Bounds bounds)`.
    pub fn new(position: Vec3, scale: Vec3, rotation: Quat, bounds: Bounds) -> Obb {
        let extents = scale.mul_elem(bounds.extents);
        Obb {
            rotation,
            position: position + rotate_managed(rotation, scale.mul_elem(bounds.center)),
            extents,
            forward: rotate_managed(rotation, FORWARD),
            right: rotate_managed(rotation, RIGHT),
            up: rotate_managed(rotation, UP),
            reject: sqr_magnitude_managed(extents),
        }
    }

    /// `OBB.ClosestPoint`: per-axis clamp; a target inside on all three returns unchanged.
    pub fn closest_point(&self, target: Vec3) -> Vec3 {
        let lhs = target - self.position;
        let mut result = self.position;
        let mut inside = [false; 3];
        for (i, (axis, extent)) in [
            (self.right, self.extents.x),
            (self.up, self.extents.y),
            (self.forward, self.extents.z),
        ]
        .into_iter()
        .enumerate()
        {
            let along = dot_managed(lhs, axis);
            if along > extent {
                result = result + axis * extent;
            } else if along < -extent {
                result = result - axis * extent;
            } else {
                inside[i] = true;
                result = result + axis * along;
            }
        }
        if inside == [true; 3] { target } else { result }
    }

    /// `OBB.Contains`: the reject sphere, then `ClosestPoint(target) == target`, where `==` is
    /// Unity's squared-distance epsilon, not bitwise.
    pub fn contains(&self, target: Vec3) -> bool {
        if sqr_magnitude_managed(target - self.position) > self.reject {
            return false;
        }
        // C#'s `9.99999944E-11f`, one ulp under `1e-10f32`.
        sqr_magnitude_managed(self.closest_point(target) - target) < 9.999_999_4e-11
    }

    /// `OBB.Distance(Vector3)` — `Vector3.Distance(target, ClosestPoint(target))`.
    pub fn distance(&self, target: Vec3) -> f32 {
        let d = target - self.closest_point(target);
        (sqr_magnitude_managed(d) as f64).sqrt() as f32
    }

    /// `OBB.SqrDistance(OBB)` — `GJK.Distance2`.
    pub fn sqr_distance(&self, other: &Obb) -> f32 {
        super::distance2(self, other)
    }

    /// `OBB.GetPoint(x, y, z)`: the point at `(x, y, z)` extents along right, up, forward.
    pub fn get_point(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.position
            + self.right * (x * self.extents.x)
            + self.up * (y * self.extents.y)
            + self.forward * (z * self.extents.z)
    }

    /// `OBB.Trace(ray, out hit, maxDistance)`: the slab test; the hit distance, clamped to 0 for
    /// a ray starting inside. `dir` is the ray's (unit) direction.
    pub fn trace(&self, origin: Vec3, dir: Vec3, max_distance: f32) -> Option<f32> {
        let lhs = origin - self.position;
        let slab = |d: f32, o: f32, e: f32| {
            if d > 0.0 {
                ((-e - o) / d, (e - o) / d)
            } else if d < 0.0 {
                ((e - o) / d, (-e - o) / d)
            } else {
                (f32::MIN, f32::MAX)
            }
        };
        let (a0, a1) = slab(
            dot_managed(dir, self.right),
            dot_managed(lhs, self.right),
            self.extents.x,
        );
        let (b0, b1) = slab(
            dot_managed(dir, self.up),
            dot_managed(lhs, self.up),
            self.extents.y,
        );
        let (c0, c1) = slab(
            dot_managed(dir, self.forward),
            dot_managed(lhs, self.forward),
            self.extents.z,
        );
        let far = a1.min(b1).min(c1);
        if far < 0.0 {
            return None;
        }
        let near = a0.max(b0).max(c0);
        if near > far {
            return None;
        }
        // `Mathf.Clamp(0f, near, far)`.
        let t = if 0.0 < near {
            near
        } else if 0.0 > far {
            far
        } else {
            0.0
        };
        (t <= max_distance).then_some(t)
    }

    /// `OBB.Intersects(OBB)` — the 15-axis separating test in `self`'s frame.
    pub fn intersects(&self, b: &Obb) -> bool {
        let (ra, rb) = (rotation_matrix(self.rotation), rotation_matrix(b.rotation));
        let d = b.position - self.position;
        let d = [d.x as f64, d.y as f64, d.z as f64];
        let t: [f64; 3] = std::array::from_fn(|i| (0..3).map(|k| ra[k][i] * d[k]).sum());
        let m: [[f64; 3]; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|j| (0..3).map(|k| ra[k][i] * rb[k][j]).sum())
        });
        let am: [[f64; 3]; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|j| m[i][j].abs() + f32::from_bits(1) as f64)
        });
        let ea = [
            self.extents.x as f64,
            self.extents.y as f64,
            self.extents.z as f64,
        ];
        let eb = [b.extents.x as f64, b.extents.y as f64, b.extents.z as f64];
        for i in 0..3 {
            let rb_i = eb[0] * am[i][0] + eb[1] * am[i][1] + eb[2] * am[i][2];
            if t[i].abs() > ea[i] + rb_i {
                return false;
            }
        }
        for j in 0..3 {
            let proj = t[0] * m[0][j] + t[1] * m[1][j] + t[2] * m[2][j];
            let ra_j = ea[0] * am[0][j] + ea[1] * am[1][j] + ea[2] * am[2][j];
            if proj.abs() > ra_j + eb[j] {
                return false;
            }
        }
        for i in 0..3 {
            let (i1, i2) = ((i + 1) % 3, (i + 2) % 3);
            for j in 0..3 {
                let (j1, j2) = ((j + 1) % 3, (j + 2) % 3);
                let proj = t[i2] * m[i1][j] - t[i1] * m[i2][j];
                let r = ea[i1] * am[i2][j]
                    + ea[i2] * am[i1][j]
                    + eb[j1] * am[i][j2]
                    + eb[j2] * am[i][j1];
                if proj.abs() > r {
                    return false;
                }
            }
        }
        true
    }

    /// The eight corners in native order: `x` outer, `+` before `-`, accumulated `((p ± rx) ± uy) ± fz`.
    pub(super) fn corners(&self) -> [Vec3; 8] {
        let (r, u, f) = (
            self.right * self.extents.x,
            self.up * self.extents.y,
            self.forward * self.extents.z,
        );
        let p = self.position;
        [
            (p + r + u) + f,
            (p + r + u) - f,
            (p + r - u) + f,
            (p + r - u) - f,
            (p - r + u) + f,
            (p - r + u) - f,
            (p - r - u) + f,
            (p - r - u) - f,
        ]
    }
}

/// `Matrix4x4.Rotate(q)`, rows.
fn rotation_matrix(q: Quat) -> [[f64; 3]; 3] {
    let (x, y, z, w) = (q.x as f64, q.y as f64, q.z as f64, q.w as f64);
    let (x2, y2, z2) = (x * 2.0, y * 2.0, z * 2.0);
    let (xx, yy, zz) = (x * x2, y * y2, z * z2);
    let (xy, xz, yz) = (x * y2, x * z2, y * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    [
        [1.0 - (yy + zz), xy - wz, xz + wy],
        [xy + wz, 1.0 - (xx + zz), yz - wx],
        [xz - wy, yz + wx, 1.0 - (xx + yy)],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::unity::euler;

    fn axis_box(position: Vec3, extents: Vec3) -> Obb {
        Obb::new(
            position,
            Vec3::ONE,
            Quat::IDENTITY,
            Bounds {
                center: Vec3::ZERO,
                extents,
            },
        )
    }

    #[test]
    fn a_quarter_turn_swaps_the_forward_and_right_axes() {
        let obb = Obb::new(
            Vec3::ZERO,
            Vec3::ONE,
            euler(0.0, 90.0, 0.0),
            Bounds::from_size(Vec3::ZERO, v3(2.0, 2.0, 2.0)),
        );
        assert!((obb.forward - v3(1.0, 0.0, 0.0)).length() < 1e-6);
        assert!((obb.right - v3(0.0, 0.0, -1.0)).length() < 1e-6);
    }

    #[test]
    fn an_off_centre_bounds_moves_the_box_not_the_transform() {
        let obb = Obb::new(
            v3(10.0, 0.0, 0.0),
            v3(2.0, 2.0, 2.0),
            Quat::IDENTITY,
            Bounds::from_size(v3(1.0, 0.0, 0.0), v3(2.0, 2.0, 2.0)),
        );
        assert_eq!(obb.position, v3(12.0, 0.0, 0.0));
        assert_eq!(obb.extents, v3(2.0, 2.0, 2.0));
    }

    #[test]
    fn closest_point_and_distance() {
        let b = axis_box(Vec3::ZERO, Vec3::ONE);
        assert_eq!(b.closest_point(v3(0.5, 0.2, -0.3)), v3(0.5, 0.2, -0.3));
        assert_eq!(b.closest_point(v3(3.0, 0.5, 0.0)), v3(1.0, 0.5, 0.0));
        assert_eq!(b.distance(v3(4.0, 5.0, 0.0)), 5.0);
        assert!(b.contains(v3(1.0, 1.0, 1.0)) && !b.contains(v3(1.01, 0.0, 0.0)));
    }
}
