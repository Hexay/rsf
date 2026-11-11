//! A collider's shape position relative to its Rigidbody as Unity derives it: through world space
//! and back through the body's worldToLocal matrix, in f32. Far from the origin the shape, and so
//! the centre of mass, sits ulps off the collider's centre, on a grid set by |R⁻¹·p|.
//! research/physx-spike.md § Mapping 1. `Compose` lists the candidates `drop-spike --com` tried.

use crate::replay::mat_rotate;

/// The shape's position in the frame of a body at `p`, `q` for a collider centred `c` there
/// (lossy-scaled): `worldToLocal · (localToWorld · c)` (`Compose::MatInv`, vanilla's).
pub fn unity(p: [f32; 3], q: [f32; 4], c: [f32; 3]) -> [f32; 3] {
    let inv = conj(q);
    mul_point(inv, mul_point(q, c, p), mat_rotate(inv, p.map(|x| -x)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compose {
    /// `f32(f32(p + c) − p)` per axis: equals `MatInv` for an unrotated body only.
    Axis,
    /// World pose `p + Matrix4x4.Rotate(q)·c`, then `PxTransform::transformInv` by the body pose.
    PxInv,
    /// World pose through `PxQuat::rotate`, back through `rotateInv`.
    PxBoth,
    /// World pose through the matrix, `w − p` back through the conjugate's matrix.
    MatBoth,
    /// `unity`: back through `SetTRInverse`'s matrix (rotation `q⁻¹`, translation `R⁻¹·(−p)`).
    MatInv,
}

pub const ALL: [Compose; 5] = [Compose::Axis, Compose::PxInv, Compose::PxBoth, Compose::MatBoth, Compose::MatInv];

/// `c`'s shape position under candidate `how` (the shape rotation stays the collider's own).
pub fn candidate(how: Compose, p: [f32; 3], q: [f32; 4], c: [f32; 3]) -> [f32; 3] {
    let rel = |off: [f32; 3]| [0, 1, 2].map(|i| (p[i] + off[i]) - p[i]);
    match how {
        Compose::Axis => rel(c),
        Compose::PxInv => px_rotate_inv(q, rel(mat_rotate(q, c))),
        Compose::PxBoth => px_rotate_inv(q, rel(px_rotate(q, c))),
        Compose::MatBoth => mat_rotate(conj(q), rel(mat_rotate(q, c))),
        Compose::MatInv => unity(p, q, c),
    }
}

/// `m·v + t` summed as Unity's `Matrix4x4f::MultiplyPoint3`: `((m0·x + m1·y) + m2·z) + t`.
fn mul_point(q: [f32; 4], v: [f32; 3], t: [f32; 3]) -> [f32; 3] {
    let r = mat_rotate(q, v);
    [r[0] + t[0], r[1] + t[1], r[2] + t[2]]
}

fn conj(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// PhysX 4.1 `PxQuat::rotate`.
fn px_rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    px_rot(q, v, false)
}

/// PhysX 4.1 `PxQuat::rotateInv`.
fn px_rotate_inv(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    px_rot(q, v, true)
}

fn px_rot(q: [f32; 4], v: [f32; 3], inv: bool) -> [f32; 3] {
    let [x, y, z, w] = q;
    let (vx, vy, vz) = (2.0 * v[0], 2.0 * v[1], 2.0 * v[2]);
    let w2 = w * w - 0.5;
    let dot2 = x * vx + y * vy + z * vz;
    let c = [y * vz - z * vy, z * vx - x * vz, x * vy - y * vx];
    let s = |i: usize, vi: f32, qi: f32| if inv { vi * w2 - c[i] * w + qi * dot2 } else { vi * w2 + c[i] * w + qi * dot2 };
    [s(0, vx, x), s(1, vy, y), s(2, vz, z)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DropOracle corpse-r2-2 (2026-11-10): vanilla's centerOfMass is the box centre through
    /// `unity`, not the axis-aligned rounding.
    #[test]
    fn corpse_far_rotated() {
        let f = f32::from_bits;
        let (p, q) = ([f(0x4420c2b1), f(0x3f669bec), f(0xc43719d4)], [0.0, f(0x3e437572), 0.0, f(0x3f7b4b0b)]);
        let c = [f(0x3ae37ff2), f(0x3ca2fba0), f(0x3b55ac04)];
        assert_eq!(unity(p, q, c)[0].to_bits(), 0x3ad00000);
        assert_ne!(candidate(Compose::Axis, p, q, c)[0].to_bits(), 0x3ad00000);
    }
}
