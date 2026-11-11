//! `PxScene::sweep` of a sphere against the terrain heightfield, as `Physics.SphereCast` runs it:
//! the scene layer's clip to the combined bounds (`GeomQueryAny::geomHit`, NpSceneQueries.cpp),
//! `sweepCapsule_HeightFieldGeom` with a zero-length capsule (GuSweepsHF.cpp), and per batch
//! `sweepCapsuleTriangles_Precise` → `sweepSphereTriangles` (GuSweepSphereTriangle.cpp).

use super::{PxField, center_extents, px_min, ray_aabb2};
use crate::math::{Vec3, v3};
use crate::mesh::sweep::keep;
use crate::mesh::sweep_scaled::reject;
use crate::mesh::sweep_tri::{sphere_impact, sweep_sphere_vs_tri};

/// `PX_MAX_SWEEP_DISTANCE`.
const MAX_SWEEP_DISTANCE: f32 = 1e8;
/// `SQ_PRUNER_INFLATION`.
const PRUNER_INFLATION: f32 = 1.01;
/// `GU_RAY_SURFACE_OFFSET`.
const SURFACE_OFFSET: f32 = 10.0;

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

fn splat(s: f32) -> Vec3 {
    v3(s, s, s)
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
        let shrunk = px_min(max, MAX_SWEEP_DISTANCE);
        let e0 = radius * PRUNER_INFLATION;
        let (c0, x0) = center_extents(origin - splat(e0), origin + splat(e0));
        let (lo1, hi1) = self.world_bounds();
        let (c1, x1) = center_extents(lo1, hi1);
        let comb = (x0 + x1) * 1.01;
        let (hit, tnear, tfar) = ray_aabb2(-comb, comb, c0 - c1, dir, shrunk);
        if !hit && tnear > tfar {
            return None;
        }
        let shifted = tnear > SURFACE_OFFSET;
        let offset = if shifted { tnear - SURFACE_OFFSET } else { 0.0 };
        let offset_vec = if shifted { dir * offset } else { Vec3::ZERO };
        let distance = px_min(tfar, shrunk) - offset;
        let mut h = self.sweep_capsule(self.pose - offset_vec, origin, radius, dir, distance)?;
        h.distance += offset;
        h.point = h.point + offset_vec;
        Some(h)
    }

    /// `sweepCapsule_HeightFieldGeom` for a sphere at `center`, the heightfield posed at `p`.
    fn sweep_capsule(&self, p: Vec3, center: Vec3, radius: f32, dir: Vec3, distance: f32) -> Option<PxSweep> {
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
