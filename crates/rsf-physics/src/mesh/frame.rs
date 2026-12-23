//! `setupWorldMatrix`: a unit-scale mesh's pose as BV4 queries use it.

use crate::math::physx::{mat33_from_quat, quat_normalized_seq};
use crate::math::{Quat, Vec3, v3};

/// The rotation's columns and the translation; `None` for the bitwise identity (`worldm_Aligned` null).
pub(super) struct MeshFrame(Option<([Vec3; 3], Vec3)>);

fn dot3(c: Vec3, v: Vec3) -> f32 {
    (c.x * v.x + c.y * v.y) + c.z * v.z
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
