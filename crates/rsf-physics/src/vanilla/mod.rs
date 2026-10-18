//! Rust.Global's own geometry (`OBB`, `GJK`), as the game evaluates it: managed C# under Mono
//! (doubles, narrowed at each float store) for `OBB`, Burst f32 for `GJK.Distance2`.
//!
//! Provenance: rust-seed-reversal `worldgen/src/unity/{gjk.rs,gjk/simplex.rs,obb.rs,quat.rs}`.

mod gjk;
mod obb;

pub use gjk::{Walk, distance2, walk};
pub use obb::{Bounds, Obb};

use crate::math::{Quat, Vec3, v3};

/// `Quaternion * Vector3` (managed): the twelve products narrow to float locals, the sums run wide.
pub fn rotate_managed(q: Quat, point: Vec3) -> Vec3 {
    let two = |v: f32| (v as f64 * 2.0) as f32;
    let (nx, ny, nz) = (two(q.x), two(q.y), two(q.z));
    let product = |a: f32, b: f32| (a as f64 * b as f64) as f32 as f64;
    let (xx, yy, zz) = (product(q.x, nx), product(q.y, ny), product(q.z, nz));
    let (xy, xz, yz) = (product(q.x, ny), product(q.x, nz), product(q.y, nz));
    let (wx, wy, wz) = (product(q.w, nx), product(q.w, ny), product(q.w, nz));
    let (px, py, pz) = (point.x as f64, point.y as f64, point.z as f64);
    v3(
        ((1.0 - (yy + zz)) * px + (xy - wz) * py + (xz + wy) * pz) as f32,
        ((xy + wz) * px + (1.0 - (xx + zz)) * py + (yz - wx) * pz) as f32,
        ((xz - wy) * px + (yz + wx) * py + (1.0 - (xx + yy)) * pz) as f32,
    )
}

/// `Vector3.Dot` (managed, wide).
pub fn dot_managed(a: Vec3, b: Vec3) -> f32 {
    (a.x as f64 * b.x as f64 + a.y as f64 * b.y as f64 + a.z as f64 * b.z as f64) as f32
}

/// `Vector3.sqrMagnitude` (managed, wide).
pub fn sqr_magnitude_managed(v: Vec3) -> f32 {
    dot_managed(v, v)
}
