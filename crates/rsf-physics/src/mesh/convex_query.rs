//! Spheres, capsules, boxes and points against a convex `MeshCollider` as PhysX 4.1 answers them, over its cooked hull:
//! `sweepCapsule_ConvexGeom`, `sweepBox_ConvexGeom` (GuSweepSharedTests.cpp), `intersect{Sphere,Capsule,Box}Convex`
//! (GuOverlapTests.cpp), `pointConvexDistance` (GuMTD.cpp). Oracle: `rsf-physx convex-query-check`.

use super::cooked::Cooked;
use crate::math::physx::{mat33_padded, quat_mul, quat_normalized_seq, rotate};
use crate::math::px_bounds::tight_convex;
use crate::math::px_query::{scene_clip_box, splat};
use crate::math::{Quat, Vec3, quat, v3};
use crate::narrow::aos;
use crate::narrow::gjk::Obb;
use crate::narrow::px_gjk::{BoxV, CapsuleV, Gjk, Margins, PxSupport, RelativeBox, gjk, least, mul, raycast};
use crate::shape::{ShapeHit, Volume};

/// The query's shape at its PhysX pose; a capsule lies along the pose's x, `half` 0: a sphere.
#[derive(Clone, Copy, Debug)]
pub enum Moved {
    Capsule { center: Vec3, rotation: Quat, half: f32, radius: f32 },
    Box { center: Vec3, rotation: Quat, half: Vec3 },
}

impl Moved {
    pub fn sphere(center: Vec3, radius: f32) -> Moved {
        Moved::Capsule { center, rotation: Quat::IDENTITY, half: 0.0, radius }
    }

    /// The capsule round `a`–`b`, posed as `PxTransformFromSegment` does.
    /// TODO(exact): the pose Unity itself gives a query capsule is not read off; an upright one's can only be this or its mirror.
    pub fn capsule(a: Vec3, b: Vec3, radius: f32) -> Moved {
        let axis = b - a;
        let height = axis.length();
        let rotation = if height < 1e-6 { Quat::IDENTITY } else { from_x_to(axis * (1.0 / height)) };
        Moved::Capsule { center: (b + a) * 0.5, rotation, half: height / 2.0, radius }
    }

    pub fn obb(o: &Obb) -> Moved {
        Moved::Box { center: o.center, rotation: o.rotation, half: o.half }
    }

    pub(crate) fn of(v: &Volume) -> Moved {
        match *v {
            Volume::Sphere { center, radius } => Moved::sphere(center, radius),
            Volume::Capsule { a, b, radius } => Moved::capsule(a, b, radius),
            Volume::Box(ref o) => Moved::obb(o),
        }
    }

    fn pose(&self) -> (Vec3, Quat) {
        match *self {
            Moved::Capsule { center, rotation, .. } | Moved::Box { center, rotation, .. } => (center, rotation),
        }
    }

    /// World extents before the pruner's inflation (`ShapeData`).
    fn extents(&self) -> Vec3 {
        let (_, q) = self.pose();
        let [x, y, z] = mat33_padded(if q.w.abs() < 0.999999 { q } else { Quat::IDENTITY });
        match *self {
            Moved::Capsule { half, radius, .. } => x.abs() * half + splat(radius),
            Moved::Box { half, .. } => (x * half.x).abs() + (y * half.y).abs() + (z * half.z).abs(),
        }
    }
}

/// `PxShortestRotation((1, 0, 0), v)`.
fn from_x_to(v: Vec3) -> Quat {
    quat_normalized_seq(if v.x > -1.0 { quat(0.0, -v.z, v.y, 1.0 + v.x) } else { quat(0.0, -1.0, 0.0, 0.0) })
}

/// `QuatMul`.
fn mul_aos(a: Quat, b: Quat) -> Quat {
    let (u, v) = (v3(a.x, a.y, a.z), v3(b.x, b.y, b.z));
    let i = aos::scale(u, b.w) + aos::scale(v, a.w) + aos::cross(u, v);
    quat(i.x, i.y, i.z, a.w * b.w - aos::dot(u, v))
}

/// `ConvexHullV` under a `PxMeshScale` without rotation.
struct HullV<'a> {
    hull: &'a Cooked,
    /// `vertex2Shape`.
    shape: [Vec3; 3],
    margins: Margins,
}

impl PxSupport for HullV<'_> {
    fn support(&self, d: Vec3) -> Vec3 {
        let [x, y, z] = self.shape.map(|c| aos::dot(c, d));
        mul(&self.shape, self.hull.furthest(v3(x, y, z)))
    }

    fn margins(&self) -> Margins {
        self.margins
    }
}

/// A cooked hull at a collider's pose.
pub struct PlacedHull<'a> {
    p: Vec3,
    q: Quat,
    scale: Vec3,
    hull: HullV<'a>,
}

impl<'a> PlacedHull<'a> {
    pub fn new(hull: &'a Cooked, position: Vec3, rotation: Quat, scale: Vec3) -> PlacedHull<'a> {
        let e = least(hull.extents.mul_elem(scale));
        let margins = Margins { margin: e * 0.1, min: e * 0.05, sweep: e * 0.025, round: false };
        let shape = [v3(scale.x, 0.0, 0.0), v3(0.0, scale.y, 0.0), v3(0.0, 0.0, scale.z)];
        PlacedHull { p: position, q: quat_normalized_seq(rotation), scale, hull: HullV { hull, shape, margins } }
    }

    /// `(distance, point, normal)` of `m` swept along unit `dir`, as `PxScene::sweep` runs it (`GeomQueryAny::geomHit`);
    /// an initial overlap is a hit at distance 0, its point and normal not PhysX's.
    pub fn sweep(&self, m: &Moved, dir: Vec3, max: f32) -> Option<(f32, Vec3, Vec3)> {
        let b = tight_convex(self.q, self.p, self.scale, &self.hull.hull.vertices, 1.0);
        let clip = scene_clip_box(m.pose().0, m.extents(), dir, max, (b.min, b.max))?;
        let at = PlacedHull { p: self.p - clip.shift, q: self.q, scale: self.scale, hull: HullV { shape: self.hull.shape, ..self.hull } };
        let (t, point, normal) = at.sweep_shape(m, dir, clip.distance)?;
        Some(if t > 0.0 || clip.offset > 0.0 { (t + clip.offset, point + clip.shift, normal) } else { (0.0, point, normal) })
    }

    /// `sweep` without the initial overlaps, which Unity drops.
    pub(crate) fn sweep_hit(&self, m: &Moved, dir: Vec3, max: f32) -> Option<ShapeHit> {
        let (t, point, normal) = self.sweep(m, dir, max).filter(|h| h.0 > 0.0)?;
        Some(ShapeHit { t, point, normal, feature: u32::MAX })
    }

    /// The narrow phase alone, unclipped.
    pub fn sweep_shape(&self, m: &Moved, dir: Vec3, max: f32) -> Option<(f32, Vec3, Vec3)> {
        let back = aos::conjugate(self.q);
        let (center, rotation) = m.pose();
        let p = aos::quat_rotate(back, center - self.p);
        let rot = mat33_padded(mul_aos(back, rotation));
        let r = aos::quat_rotate_inv(self.q, aos::neg(aos::scale(dir, max)));
        let (toi, normal, on_moved) = match *m {
            Moved::Capsule { half, radius, .. } => raycast(&capsule(p, &rot, half, radius), &self.hull, p, r, radius)?,
            Moved::Box { half, .. } => raycast(&RelativeBox { half: BoxV(half), p, rot }, &self.hull, p, r, 0.0)?,
        };
        let length = max * toi;
        let point = aos::scale(dir, length) + aos::quat_transform(self.q, self.p, on_moved);
        Some((length, point, aos::normalize(aos::quat_rotate(self.q, normal))))
    }

    pub fn overlaps(&self, m: &Moved) -> bool {
        let (p, rot) = self.local(m);
        let status = match *m {
            Moved::Capsule { half, radius, .. } => gjk(&capsule(p, &rot, half, radius), &self.hull, p, 0.0),
            Moved::Box { half, .. } => gjk(&RelativeBox { half: BoxV(half), p, rot }, &self.hull, p, 0.0),
        };
        status == Gjk::Contact
    }

    /// The point of the hull closest to `point`; `None` inside it.
    pub fn closest_point(&self, point: Vec3) -> Option<Vec3> {
        let (p, _) = self.local(&Moved::sphere(point, 0.0));
        match gjk(&CapsuleV { p0: p, p1: p, radius: 0.0 }, &self.hull, p, f32::MAX) {
            Gjk::Close(on_hull) => Some(rotate(self.q, on_hull) + self.p),
            Gjk::Contact | Gjk::Apart => None,
        }
    }

    /// `PxTransform::transformInv`, scalar, where the sweeps' is SSE.
    fn local(&self, m: &Moved) -> (Vec3, [Vec3; 3]) {
        let back = quat(-self.q.x, -self.q.y, -self.q.z, self.q.w);
        let (center, rotation) = m.pose();
        (rotate(back, center - self.p), mat33_padded(quat_mul(back, rotation)))
    }
}

fn capsule(p: Vec3, rot: &[Vec3; 3], half: f32, radius: f32) -> CapsuleV {
    if half == 0.0 {
        return CapsuleV { p0: p, p1: p, radius };
    }
    let along = mul(rot, v3(half, 0.0, 0.0));
    CapsuleV { p0: p + along, p1: p - along, radius }
}

#[cfg(test)]
#[path = "convex_query_tests.rs"]
mod tests;
