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

/// The engine's `1 / x`: `rcpps` and two Newton steps, the first from 2 + 2 ulps; 0 under 1e-9.
/// Gotcha: `rcpps` is the CPU's own table. AMD and Intel agree within 12 ulps of 1, not everywhere.
fn recip(x: f32) -> f32 {
    let r0 = crate::mesh::bv4::rcp_fast(x);
    let r1 = (f32::from_bits(0x4000_0002) - r0 * x) * r0;
    let r2 = (2.0 - x * r1) * r1;
    match x.abs() < f32::from_bits(0x3089_705f) {
        true => 0.0,
        false if r2.is_nan() => r0,
        false => r2,
    }
}

/// port: Transform.SetParent(Transform,bool worldPositionStays) — the `localScale` it writes, as UnityPlayer.so's
/// 0xa5d5e0 (26139947) computes it: the old lossy scale over `diag(R(world)⁻¹ · RS_parent · R(local))`.
/// `old` and `parent` root first, `world` the node's rotation before, `local` the local one it stores after.
pub fn reparent_scale<A, B>(old: A, world: Quat, parent: B, local: Quat) -> Vec3
where
    A: IntoIterator<Item = (Quat, Vec3)>,
    A::IntoIter: DoubleEndedIterator,
    B: IntoIterator<Item = (Quat, Vec3)>,
    B::IntoIter: DoubleEndedIterator,
{
    let was = lossy_scale(old, world);
    let Some(parent) = world_rs(parent) else { return was };
    let m = mul(&rotation(world.conjugate()), &mul(&parent, &rotation(local)));
    v3(was.x * recip(m[0][0]), was.y * recip(m[1][1]), was.z * recip(m[2][2]))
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
        let was = q([0, 0x3f6abec5, 0, 0x3ecc42f6]);
        let s = reparent_scale([(was, Vec3::ONE)], was, [(bridge, Vec3::ONE)], local);
        assert_eq!([s.x.to_bits(), s.y.to_bits(), s.z.to_bits()], [0x3f80_0001, 0x3f80_0000, 0x3f80_0001]);
    }

    /// Player boat parts: (world rotation, old scale x, the boat's rotation, the local rotation, vanilla's localScale x). The first
    /// two (boat-motion's floor and hull) are known by their shapes' lossy scale 1 + 1 ulp; the rest are accept-boats-v5b's and
    /// v6b's after an edit, the old boat's heading taken as the new one's.
    #[test]
    fn reparent_scale_matches_vanillas_boat_parts() {
        type Row = ([u32; 4], u32, [u32; 4], [u32; 4], u32);
        const ROWS: [Row; 10] = [
            ([0x0, 0x3f3504f4, 0x0, 0x3f3504f2], 0x3f800000, [0x0, 0x33bbbd2e, 0x0, 0x3f800000], [0x80000000, 0x3f3504f4, 0x80000000, 0x3f3504f4], 0x3f7ffffe),
            ([0x0, 0x3f3504f4, 0xb384c063, 0x3f3504f2], 0x3f800000, [0x0, 0x33bbbd2e, 0x0, 0x3f800000], [0x27c2b545, 0x3f3504f4, 0xb384c064, 0x3f3504f4], 0x3f7ffffe),
            ([0x2da6d2b7, 0x3f34f6bc, 0xb384c062, 0x3f35132a], 0x3f800002, [0x80000000, 0x39a0d444, 0x80000000, 0xbf7fffff], [0xa742c001, 0xbf3504f4, 0x3384c063, 0xbf3504f4], 0x3f800001),
            ([0x3384c062, 0xbf35132a, 0x2da6d2b7, 0x3f34f6bc], 0x3f800002, [0x80000000, 0x39a0d444, 0x80000000, 0xbf7fffff], [0xb384c063, 0x3f3504f4, 0xa742c001, 0xbf3504f4], 0x3f800001),
            ([0xb404c062, 0x3f35132a, 0xae26cfe4, 0xbf34f6bc], 0x3f800002, [0x80000000, 0x39a0d444, 0x80000000, 0xbf7fffff], [0x3404c063, 0xbf3504f4, 0x2750c001, 0x3f3504f4], 0x3f800001),
            ([0xb3bbcbeb, 0x3f7fffff, 0x33bbae6f, 0x39a0d4b0], 0x3f7fffff, [0x80000000, 0x39a0d444, 0x80000000, 0xbf7fffff], [0x33bbbd2d, 0xbf800000, 0xb3bbbd2d, 0xb1580000], 0x3f7fffff),
            ([0x2d99b13d, 0xbf35120d, 0x3384c062, 0xbf34f7d9], 0x3f800002, [0x80000000, 0x399436d8, 0x80000000, 0x3f800000], [0xa742a000, 0xbf3504f4, 0x3384c063, 0xbf3504f4], 0x3f800002),
            ([0xb384c062, 0x3f34f7d9, 0x2d99b13d, 0xbf35120d], 0x3f800002, [0x80000000, 0x399436d8, 0x80000000, 0x3f800000], [0xb384c063, 0x3f3504f4, 0xa742a000, 0xbf3504f4], 0x3f800002),
            ([0x3404c062, 0xbf34f7d9, 0xae19b410, 0x3f35120d], 0x3f800002, [0x80000000, 0x399436d8, 0x80000000, 0x3f800000], [0x3404c063, 0xbf3504f4, 0x27508000, 0x3f3504f4], 0x3f800002),
            ([0x33bbaf98, 0xbf800000, 0xb3bbcac4, 0x3994366c], 0x3f800001, [0x80000000, 0x399436d8, 0x80000000, 0x3f800000], [0x33bbbd2e, 0xbf800000, 0xb3bbbd2e, 0xb157fffe], 0x3f800003),
        ];
        for (i, (world, was, boat, local, vanilla)) in ROWS.into_iter().enumerate() {
            let (world, was) = (q(world), f32::from_bits(was));
            let s = reparent_scale([(world, v3(was, was, was))], world, [(q(boat), Vec3::ONE)], q(local));
            assert_eq!(s.x.to_bits(), vanilla, "row {i}");
        }
    }
}
