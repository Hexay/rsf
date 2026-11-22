//! `Transform.lossyScale` as the engine computes it, not as a matrix decomposition reads it back.
//!
//! `diag(R(q_world)⁻¹ · RS_world)`: `RS_world` is the product of each level's
//! `R(localRotation)·S(localScale)`, `q_world` the leaf's world rotation, all f32. On a unit-scale
//! chain this lands on 1.0, 0.99999988 or 1.00000012 by rounding, and PhysX's
//! `PxMeshScale::isIdentity()` is bitwise, so the value picks the mesh raycast path
//! (`mesh::raycast`). From rust-worldgen-rs `unity/lossyscale.rs` (Windows: root-down fold); the
//! Linux player folds child-upward — rsf-server's `lossy_scale` oracle rows, 400/400 given
//! vanilla's world rotation.

use super::{Quat, Vec3, v3};

type M3 = [[f32; 3]; 3];

/// `QuaternionToMatrix`, row-major `m[row][col]`.
fn rotation(q: Quat) -> M3 {
    let (x2, y2, z2) = (q.x + q.x, q.y + q.y, q.z + q.z);
    let (xx, yy, zz) = (q.x * x2, q.y * y2, q.z * z2);
    let (xy, xz, yz) = (q.x * y2, q.x * z2, q.y * z2);
    let (wx, wy, wz) = (q.w * x2, q.w * y2, q.w * z2);
    [
        [1.0 - (yy + zz), xy - wz, xz + wy],
        [xy + wz, 1.0 - (xx + zz), yz - wx],
        [xz - wy, yz + wx, 1.0 - (xx + yy)],
    ]
}

/// Each entry is `a0·b0 + (a1·b1 + a2·b2)`.
fn mul(a: &M3, b: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| a[i][0] * b[0][j] + (a[i][1] * b[1][j] + a[i][2] * b[2][j])))
}

fn scale(s: Vec3) -> M3 {
    [[s.x, 0.0, 0.0], [0.0, s.y, 0.0], [0.0, 0.0, s.z]]
}

/// port: Transform.lossyScale (native) — `levels` root first, each `(localRotation, localScale)`; `world` the leaf's `Transform.rotation`.
/// `RS_world` folds child-upward, `R0S0·(R1S1·(…))`, like the hierarchy's rotation on Linux.
pub fn lossy_scale<I>(levels: I, world: Quat) -> Vec3
where
    I: IntoIterator<Item = (Quat, Vec3)>,
    I::IntoIter: DoubleEndedIterator,
{
    let mut rs: Option<M3> = None;
    for (q, s) in levels.into_iter().rev() {
        let here = mul(&rotation(q), &scale(s));
        rs = Some(match rs {
            None => here,
            Some(child) => mul(&here, &child),
        });
    }
    let Some(rs) = rs else { return Vec3::ONE };
    let m = mul(&rotation(world.conjugate()), &rs);
    v3(m[0][0], m[1][1], m[2][2])
}

fn world_rs<I>(levels: I) -> Option<M3>
where
    I: IntoIterator<Item = (Quat, Vec3)>,
    I::IntoIter: DoubleEndedIterator,
{
    levels.into_iter().rev().map(|(q, s)| mul(&rotation(q), &scale(s))).reduce(|child, here| mul(&here, &child))
}

/// `Matrix3x3f::Invert`: the adjugate times `1 / det`.
fn invert(a: &M3) -> M3 {
    let c = |r0: usize, c0: usize, r1: usize, c1: usize| a[r0][c0] * a[r1][c1] - a[r0][c1] * a[r1][c0];
    let adj = [
        [c(1, 1, 2, 2), c(0, 2, 2, 1), c(0, 1, 1, 2)],
        [c(1, 2, 2, 0), c(0, 0, 2, 2), c(0, 2, 1, 0)],
        [c(1, 0, 2, 1), c(0, 1, 2, 0), c(0, 0, 1, 1)],
    ];
    let det = a[0][0] * adj[0][0] + a[0][1] * adj[1][0] + a[0][2] * adj[2][0];
    let d = 1.0 / det;
    std::array::from_fn(|i| std::array::from_fn(|j| adj[i][j] * d))
}

/// port: Transform.SetParent(Transform,bool worldPositionStays) (native `SetWorldRotationAndScale`) — the new
/// `localScale`: `diag(inverse(RS_new) · RS_old)`, `RS_new` the new chain's with the node's scale 1
/// (`new_levels`, root first, the node last). Fitted on vanilla h1 under the swing bridge.
pub fn reparent_scale<A, B>(old_levels: A, new_levels: B) -> Vec3
where
    A: IntoIterator<Item = (Quat, Vec3)>,
    A::IntoIter: DoubleEndedIterator,
    B: IntoIterator<Item = (Quat, Vec3)>,
    B::IntoIter: DoubleEndedIterator,
{
    let (Some(old), Some(new)) = (world_rs(old_levels), world_rs(new_levels)) else { return Vec3::ONE };
    let m = mul(&invert(&new), &old);
    v3(m[0][0], m[1][1], m[2][2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::quat;

    fn q(b: [u32; 4]) -> Quat {
        quat(f32::from_bits(b[0]), f32::from_bits(b[1]), f32::from_bits(b[2]), f32::from_bits(b[3]))
    }

    /// Vanilla h1 parented to the harbor swing bridge (out/events20/heli-full2 f5550: `ls`).
    #[test]
    fn reparent_scale_matches_vanilla_heli() {
        let bridge = q([0, 0x3d1c69ff, 0, 0x3f7fd033]);
        let local = q([0x8000_0000, 0x3f66ac85, 0x8000_0000, 0x3ede0a80]);
        let s = reparent_scale([(q([0, 0x3f6abec5, 0, 0x3ecc42f6]), Vec3::ONE)], [(bridge, Vec3::ONE), (local, Vec3::ONE)]);
        assert_eq!([s.x.to_bits(), s.y.to_bits(), s.z.to_bits()], [0x3f80_0001, 0x3f80_0000, 0x3f80_0001]);
    }
}
