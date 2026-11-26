//! `Gu::computeBounds` (PhysX 4.1 GuBounds.cpp:210; UnityPlayer.so 26139947 0x201ec50) for the primitive
//! shapes, contact offset 0: the world box a shape at a global pose enters the static pruner with. Native
//! check: `rsf-physics bounds-check` (physx_oracle `cb`).

use super::physx::{basis_vector0, mat33_padded};
use super::{Aabb, Quat, Vec3, v3};

/// `SQ_PRUNER_INFLATION` (SqPruner.h:66): an add's and a static transform sync's bounds (tools/truth
/// ColliderPoseOracle; PHYSICS.md § Static tree bounds).
pub const PRUNER_INFLATION: f32 = 1.01;

/// A primitive shape at its PhysX global pose, as the scene-query pruner bounds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PxShape {
    Sphere { p: Vec3, radius: f32 },
    /// `half_axis`: `getBasisVector0 · halfHeight` of the pose.
    Capsule { p: Vec3, half_axis: Vec3, radius: f32 },
    Box { p: Vec3, q: Quat, half: Vec3 },
}

impl PxShape {
    /// `Gu::computeBounds` at `inflation`.
    pub fn bounds(&self, inflation: f32) -> Aabb {
        match *self {
            PxShape::Sphere { p, radius } => sphere(p, radius, inflation),
            PxShape::Capsule { p, half_axis, radius } => segment(p, half_axis, radius, inflation),
            PxShape::Box { p, q, half } => cuboid(q, p, half, inflation),
        }
    }
}

fn around(p: Vec3, e: Vec3) -> Aabb {
    Aabb { min: p - e, max: p + e }
}

/// A sphere at `p`: `(radius + 0) · inflation` on each axis.
pub fn sphere(p: Vec3, radius: f32, inflation: f32) -> Aabb {
    let e = (radius + 0.0) * inflation;
    around(p, v3(e, e, e))
}

/// A capsule along the pose's `getBasisVector0`: `(|d|·halfHeight + radius + 0) · inflation` per axis.
pub fn capsule(q: Quat, p: Vec3, radius: f32, half_height: f32, inflation: f32) -> Aabb {
    let d = basis_vector0(q).abs();
    let e = |a: f32| (a * half_height + radius + 0.0) * inflation;
    around(p, v3(e(d.x), e(d.y), e(d.z)))
}

/// `capsule` from its segment: `half_axis` is `getBasisVector0 · halfHeight`, so `|half_axis|` is `|d|·halfHeight`.
pub fn segment(p: Vec3, half_axis: Vec3, radius: f32, inflation: f32) -> Aabb {
    let d = half_axis.abs();
    let e = |a: f32| (a + radius + 0.0) * inflation;
    around(p, v3(e(d.x), e(d.y), e(d.z)))
}

/// A box: `basisExtentV` over `PxMat33Padded(q)`'s columns, `(|c0·hx| + |c1·hy|) + |c2·hz|`, `+ 0`, `· inflation`.
pub fn cuboid(q: Quat, p: Vec3, half: Vec3, inflation: f32) -> Aabb {
    let [c0, c1, c2] = mat33_padded(q);
    let e = ((c0 * half.x).abs() + (c1 * half.y).abs()) + (c2 * half.z).abs();
    around(p, v3((e.x + 0.0) * inflation, (e.y + 0.0) * inflation, (e.z + 0.0) * inflation))
}