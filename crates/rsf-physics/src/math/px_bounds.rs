//! `Gu::computeBounds` (PhysX 4.1 GuBounds.cpp:210; UnityPlayer.so 26139947 0x201ec50) for every shape but
//! planes and heightfields, contact offset 0: the world box a shape at a global pose enters the static pruner with. Native
//! check: `rsf-physics bounds-check` (physx_oracle `cb`).

use super::physx::{basis_vector0, mat33_padded};
use super::{Aabb, Quat, Vec3, v3};

/// `SQ_PRUNER_INFLATION` (SqPruner.h:66): an add's and a static transform sync's bounds (tools/truth
/// ColliderPoseOracle; PHYSICS.md § Static tree bounds).
pub const PRUNER_INFLATION: f32 = 1.01;

/// A shape at its PhysX global pose, as the scene-query pruner bounds it.
#[derive(Clone, Debug)]
pub enum PxShape {
    Sphere { p: Vec3, radius: f32 },
    /// `half_axis`: `getBasisVector0 · halfHeight` of the pose.
    Capsule { p: Vec3, half_axis: Vec3, radius: f32 },
    Box { p: Vec3, q: Quat, half: Vec3 },
    /// A triangle mesh, or a convex without `eTIGHT_BOUNDS`: its cooked local AABB under `PxMeshScale(scale)`.
    Mesh { p: Vec3, q: Quat, scale: Vec3, local: Aabb },
    /// A convex with `eTIGHT_BOUNDS`: its hull vertices.
    TightConvex { p: Vec3, q: Quat, scale: Vec3, hull: std::sync::Arc<crate::mesh::TriMesh> },
}

impl PxShape {
    /// `Gu::computeBounds` at `inflation`.
    pub fn bounds(&self, inflation: f32) -> Aabb {
        match self {
            PxShape::Sphere { p, radius } => sphere(*p, *radius, inflation),
            PxShape::Capsule { p, half_axis, radius } => segment(*p, *half_axis, *radius, inflation),
            PxShape::Box { p, q, half } => cuboid(*q, *p, *half, inflation),
            PxShape::Mesh { p, q, scale, local } => mesh(*q, *p, *scale, local, inflation),
            PxShape::TightConvex { p, q, scale, hull } => tight_convex(*q, *p, *scale, hull.vertices(), inflation),
        }
    }
}

/// `PxMat33::transform`: `(c0·x + c1·y) + c2·z` (also `multiply3x3V`).
fn transform(m: &[Vec3; 3], v: Vec3) -> Vec3 {
    m[0] * v.x + m[1] * v.y + m[2] * v.z
}

/// `PxMat33Padded(q)`, times `PxMeshScale(scale).toMat33()` (identity rotation) unless every scale bit is 1.0
/// (`isNonIdentity`, `computeScaledMatrix`).
fn scaled_basis(q: Quat, scale: Vec3) -> [Vec3; 3] {
    let rot = mat33_padded(q);
    if [scale.x, scale.y, scale.z].iter().all(|s| s.to_bits() == 1.0f32.to_bits()) {
        return rot;
    }
    // toMat33: (I^T with columns scaled) * I
    let t = [v3(scale.x, 0.0 * scale.x, 0.0 * scale.x), v3(0.0 * scale.y, scale.y, 0.0 * scale.y), v3(0.0 * scale.z, 0.0 * scale.z, scale.z)];
    let ident = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
    let s = ident.map(|c| transform(&t, c));
    s.map(|c| transform(&rot, c))
}

/// `computeMeshBounds` (`transformNoEmptyTestV` of the local centre / extents) then `inflateBounds`.
pub fn mesh(q: Quat, p: Vec3, scale: Vec3, local: &Aabb, inflation: f32) -> Aabb {
    let rot = scaled_basis(q, scale);
    let (center, extents) = ((local.min + local.max) * 0.5, (local.max - local.min) * 0.5);
    let c = transform(&rot, center) + p;
    let e = ((rot[0] * extents.x).abs() + (rot[1] * extents.y).abs()) + (rot[2] * extents.z).abs();
    around(c, v3((e.x + 0.0) * inflation, (e.y + 0.0) * inflation, (e.z + 0.0) * inflation))
}

/// The `eTIGHT_BOUNDS` convex branch: min / max of the rotated, scaled hull vertices, `± 0`, `+ p`, then
/// centre `(max + min)·0.5` and extents `(max − min)·(0.5·inflation)`.
pub fn tight_convex(q: Quat, p: Vec3, scale: Vec3, hull: &[Vec3], inflation: f32) -> Aabb {
    let rot = scaled_basis(q, scale);
    let mut it = hull.iter().map(|&v| transform(&rot, v));
    let Some(first) = it.next() else { return around(p, Vec3::ZERO) };
    let (mut lo, mut hi) = (first, first);
    // minps / maxps: the second operand unless the first is strictly smaller / larger
    let min = |a: f32, b: f32| if a < b { a } else { b };
    let max = |a: f32, b: f32| if a > b { a } else { b };
    for v in it {
        lo = v3(min(lo.x, v.x), min(lo.y, v.y), min(lo.z, v.z));
        hi = v3(max(hi.x, v.x), max(hi.y, v.y), max(hi.z, v.z));
    }
    let (lo, hi) = ((lo - v3(0.0, 0.0, 0.0)) + p, (hi + v3(0.0, 0.0, 0.0)) + p);
    let c = (hi + lo) * 0.5;
    let e = (hi - lo) * (0.5 * inflation);
    Aabb { min: c - e, max: c + e }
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