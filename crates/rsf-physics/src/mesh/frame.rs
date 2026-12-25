//! `setupWorldMatrix`: a unit-scale mesh's pose as BV4 queries use it, and the skew of the scaled and convex ones.

use crate::math::physx::{mat33_from_quat, quat_normalized_seq, rotate_inv};
use crate::math::{Quat, Vec3, quat, v3};

/// The rotation's columns and the translation; `None` for the bitwise identity (`worldm_Aligned` null).
pub(super) struct MeshFrame(Option<([Vec3; 3], Vec3)>);

fn dot3(c: Vec3, v: Vec3) -> f32 {
    (c.x * v.x + c.y * v.y) + c.z * v.z
}

/// `world2vertexSkew = scale.getInverse() * pose.getInverse()`, the analytic inverse: its columns and translation.
pub(super) struct Skew([Vec3; 3], Vec3);

impl Skew {
    /// `q` normalised.
    pub fn new(p: Vec3, q: Quat, scale: Vec3) -> Skew {
        let inv_s = v3(1.0 / scale.x, 1.0 / scale.y, 1.0 / scale.z);
        let columns = mat33_from_quat(quat(-q.x, -q.y, -q.z, q.w)).map(|c| inv_s.mul_elem(c));
        Skew(columns, inv_s.mul_elem(rotate_inv(q, -p)))
    }

    pub fn dir(&self, v: Vec3) -> Vec3 {
        let [m0, m1, m2] = self.0;
        v3(
            (m0.x * v.x + m1.x * v.y) + m2.x * v.z,
            (m0.y * v.x + m1.y * v.y) + m2.y * v.z,
            (m0.z * v.x + m1.z * v.y) + m2.z * v.z,
        )
    }

    pub fn point(&self, v: Vec3) -> Vec3 {
        self.dir(v) + self.1
    }

    /// `rotateTranspose`: a vertex-space normal's world direction, not normalised.
    pub fn world_normal(&self, n: Vec3) -> Vec3 {
        let [x, y, z] = self.0.map(|c| dot3(c, n));
        v3(x, y, z)
    }
}

impl MeshFrame {
    pub fn new(position: Vec3, rotation: Quat) -> MeshFrame {
        let q = quat_normalized_seq(rotation);
        let identity_rot = q.x.to_bits() == 0 && q.y.to_bits() == 0 && q.z.to_bits() == 0 && q.w.to_bits() == 1f32.to_bits();
        let zero_pos = position.x.to_bits() == 0 && position.y.to_bits() == 0 && position.z.to_bits() == 0;
        MeshFrame((!identity_rot || !zero_pos).then(|| {
            let columns = if identity_rot { [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)] } else { mat33_from_quat(q) };
            (columns, position)
        }))
    }

    /// `inverseTransform`.
    pub fn local_point(&self, point: Vec3) -> Vec3 {
        let Some((c, p)) = self.0 else { return point };
        let [x, y, z] = c.map(|c| dot3(c, point) - dot3(c, p));
        v3(x, y, z)
    }

    pub fn local_dir(&self, dir: Vec3) -> Vec3 {
        let Some((c, _)) = self.0 else { return dir };
        let [x, y, z] = c.map(|c| dot3(c, dir));
        v3(x, y, z)
    }

    /// `PxMat44::transform`: the columns scaled and summed, then the translation.
    pub fn world_point(&self, v: Vec3) -> Vec3 {
        let Some(([c0, c1, c2], p)) = self.0 else { return v };
        c0 * v.x + c1 * v.y + c2 * v.z + p
    }
}
