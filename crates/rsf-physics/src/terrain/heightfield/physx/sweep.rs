//! `PxScene::sweep` of a sphere against the terrain heightfield, as `Physics.SphereCast` runs it:
//! the scene layer's clip to the combined bounds (`GeomQueryAny::geomHit`, NpSceneQueries.cpp),
//! `sweepCapsule_HeightFieldGeom` with a zero-length capsule (GuSweepsHF.cpp), and per batch
//! `sweepCapsuleTriangles_Precise` → `sweepSphereTriangles` (GuSweepSphereTriangle.cpp).

use super::{PxField, center_extents};
use crate::math::Vec3;
use crate::math::px_query::{scene_clip, splat};
use crate::mesh::sweep::keep;
use crate::mesh::sweep_scaled::reject;
use crate::mesh::sweep_tri::{sphere_impact, sweep_sphere_vs_tri};

/// A blocking sweep hit. `distance == 0` is an initial overlap (normal `-dir`, no position).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PxSweep {
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub triangle: u32,
}

enum Batch {
    Overlap(usize),
    Hit(PxSweep),
}

/// `sweepSphereTriangles` (no cached index, single-sided, closest hit, initial overlap tested).
fn sweep_sphere_triangles(tris: &[[Vec3; 3]], center: Vec3, radius: f32, dir: Vec3, distance: f32) -> Option<Batch> {
    let (mut cur_t, mut best_align) = (distance, 2.0f32);
    let dpc0 = center.dot(dir);
    let mut index = None;
    for (i, tri) in tris.iter().enumerate() {
        if reject(center, dir, cur_t, radius, tri, dpc0) {
            continue;
        }
        let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
        if n.dot(dir) > 0.0 {
            continue;
        }
        let m = n.length();
        if m == 0.0 {
            continue;
        }
        let n = n * (1.0 / m);
        let Some(d) = sweep_sphere_vs_tri(tri, n, center, radius, dir) else { continue };
        let align = -n.dot(dir).abs();
        if !keep(d, align, cur_t, best_align, distance) {
            continue;
        }
        if d == 0.0 {
            return Some(Batch::Overlap(i));
        }
        cur_t = d;
        index = Some(i);
        best_align = align;
    }
    let i = index?;
    let (point, normal) = sphere_impact(center, dir, cur_t, &tris[i]);
    Some(Batch::Hit(PxSweep { distance: cur_t, point, normal, triangle: i as u32 }))
}

impl PxField {
    /// `PxScene::sweep(PxSphereGeometry(radius), origin, dir, max)` with the terrain as the only
    /// shape: the closest blocking hit, the initial-overlap one included.
    pub(crate) fn sweep_sphere(&self, origin: Vec3, radius: f32, dir: Vec3, max: f32) -> Option<PxSweep> {
        let clip = scene_clip(origin, radius, dir, max, self.world_bounds())?;
        let mut h = self.sweep_capsule(self.pose - clip.shift, origin, radius, dir, clip.distance)?;
        h.distance += clip.offset;
        h.point = h.point + clip.shift;
        Some(h)
    }

    /// The scene layer's narrowphase call: the heightfield's (shifted) pose and the clipped distance.
    pub(crate) fn sweep_inputs(&self, origin: Vec3, radius: f32, dir: Vec3, max: f32) -> Option<(Vec3, f32)> {
        let clip = scene_clip(origin, radius, dir, max, self.world_bounds())?;
        Some((self.pose - clip.shift, clip.distance))
    }

    /// `sweepCapsule_HeightFieldGeom` for a sphere at `center`, the heightfield posed at `p`.
    pub(crate) fn sweep_capsule(&self, p: Vec3, center: Vec3, radius: f32, dir: Vec3, distance: f32) -> Option<PxSweep> {
        let box_center = (center + center) * 0.5;
        let local_center = box_center + (-p);
        let (_, extent) = center_extents(local_center - splat(radius), local_center + splat(radius));
        let (mut lo, mut hi) = self.local_bounds();
        lo = lo - extent;
        hi = hi + extent;

        let mut best: Option<PxSweep> = None;
        let mut tris = Vec::with_capacity(64);
        self.trace(local_center, dir, distance, (lo, hi), extent, |indices| {
            tris.clear();
            tris.extend(indices.iter().map(|&i| self.triangle(i, p)));
            match sweep_sphere_triangles(&tris, center, radius, dir, distance) {
                None => true,
                Some(Batch::Overlap(i)) => {
                    best = Some(PxSweep { distance: 0.0, point: Vec3::ZERO, normal: -dir, triangle: indices[i] });
                    false
                }
                Some(Batch::Hit(h)) => {
                    if best.is_none_or(|b| h.distance <= b.distance) {
                        best = Some(PxSweep { triangle: indices[h.triangle as usize], ..h });
                    }
                    true
                }
            }
        });
        best
    }
}
