//! PhysX 4.1's own quaternion and matrix spellings, which the mesh raycast must use to stay
//! bit-exact. Equal to the `vec` ones algebraically, not in f32.
//!
//! Provenance: copied from rust-seed-reversal `worldgen/src/unity/physx/raycast/transform.rs`.

use super::vec::{Quat, Vec3, quat, v3};

/// `PxMat33(const PxQuat&)` — the three columns.
pub fn mat33_from_quat(q: Quat) -> [Vec3; 3] {
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, yy, zz) = (x2 * x, y2 * y, z2 * z);
    let (xy, xz, xw) = (x2 * y, x2 * z, x2 * w);
    let (yz, yw, zw) = (y2 * z, y2 * w, z2 * w);
    [
        v3(1.0 - yy - zz, xy + zw, xz - yw),
        v3(xy - zw, 1.0 - xx - zz, yz + xw),
        v3(xz + yw, yz - xw, 1.0 - xx - yy),
    ]
}

/// `PxMat33Padded(q)` (SSE `QuatGetMat33V`): the diagonal is `v·2v + (2w·w − 1)`, unlike
/// `PxMat33(q)`'s `1 − aa − bb`; off-diagonals equal `mat33_from_quat`'s. Gu::computeBounds uses it.
pub fn mat33_padded(q: Quat) -> [Vec3; 3] {
    let (x2, y2, z2, w2) = (q.x + q.x, q.y + q.y, q.z + q.z, q.w + q.w);
    // `V4MulAdd(q2, w, (0, 0, 0, -1))`: the `+ 0.0` turns a -0 product into +0 as SSE does.
    let (xw, yw, zw, ww) = (x2 * q.w + 0.0, y2 * q.w + 0.0, z2 * q.w + 0.0, w2 * q.w + -1.0);
    [
        v3(q.x * x2 + ww, q.y * x2 + zw, q.z * x2 + -yw),
        v3(q.x * y2 + -zw, q.y * y2 + ww, q.z * y2 + xw),
        v3(q.x * z2 + yw, q.y * z2 + -xw, q.z * z2 + ww),
    ]
}

/// `PxQuat::getNormalized`: reciprocal-then-multiply, with the magnitude summed pairwise
/// `(x²+y²)+(z²+w²)`. `NpRigidStatic::setGlobalPose` stores the pose through this, so every
/// consumer of a static actor's rotation must use it.
pub fn quat_normalized(q: Quat) -> Quat {
    let mag_sq = (q.x * q.x + q.y * q.y) + (q.z * q.z + q.w * q.w);
    let s = 1.0f32 / mag_sq.sqrt();
    quat(q.x * s, q.y * s, q.z * s, q.w * s)
}

/// `quat_normalized` with the magnitude summed in order `((x²+y²)+z²)+w²`: the pose Unity gives a
/// static collider's actor (PHYSICS.md § Sphere sweeps, capsules; fitted on live PxShapes).
pub fn quat_normalized_seq(q: Quat) -> Quat {
    let mag_sq = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w;
    let s = 1.0f32 / mag_sq.sqrt();
    quat(q.x * s, q.y * s, q.z * s, q.w * s)
}

/// `PxQuat::getBasisVector0`, the axis a capsule shape lies along.
pub fn basis_vector0(q: Quat) -> Vec3 {
    let (x2, w2) = (q.x * 2.0, q.w * 2.0);
    v3((q.w * w2) - 1.0 + q.x * x2, (q.z * w2) + q.y * x2, (-q.y * w2) + q.z * x2)
}

/// `PxQuat::operator*(q)`, terms summed left to right.
pub fn quat_mul(a: Quat, b: Quat) -> Quat {
    quat(
        a.w * b.x + b.w * a.x + a.y * b.z - b.y * a.z,
        a.w * b.y + b.w * a.y + a.z * b.x - b.z * a.x,
        a.w * b.z + b.w * a.z + a.x * b.y - b.x * a.y,
        a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
    )
}

/// `PxQuat::rotate`, transcribed: `w*w - 0.5` and doubled components round differently from the
/// textbook form.
pub fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let (vx, vy, vz) = (2.0 * v.x, 2.0 * v.y, 2.0 * v.z);
    let w2 = q.w * q.w - 0.5;
    let dot2 = q.x * vx + q.y * vy + q.z * vz;
    v3(
        vx * w2 + (q.y * vz - q.z * vy) * q.w + q.x * dot2,
        vy * w2 + (q.z * vx - q.x * vz) * q.w + q.y * dot2,
        vz * w2 + (q.x * vy - q.y * vx) * q.w + q.z * dot2,
    )
}

/// `PxQuat::rotateInv` — the same expression with the cross term negated.
pub fn rotate_inv(q: Quat, v: Vec3) -> Vec3 {
    let (vx, vy, vz) = (2.0 * v.x, 2.0 * v.y, 2.0 * v.z);
    let w2 = q.w * q.w - 0.5;
    let dot2 = q.x * vx + q.y * vy + q.z * vz;
    v3(
        vx * w2 - (q.y * vz - q.z * vy) * q.w + q.x * dot2,
        vy * w2 - (q.z * vx - q.x * vz) * q.w + q.y * dot2,
        vz * w2 - (q.x * vy - q.y * vx) * q.w + q.z * dot2,
    )
}
