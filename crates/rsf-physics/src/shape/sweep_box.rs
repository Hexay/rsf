//! `Geom::sweep_box`: one collider's part of `Physics.BoxCast` (PhysX 4.1 `sweepBox_*Geom`).

use super::posed_mesh::{Hull, mesh_candidates};
use super::{Geom, ShapeHit};
use crate::math::{Aabb, Vec3};
use crate::mesh::convex_query::Moved;
use crate::narrow::box_cast::{Swept, cast_box_convex, tri_box_sweep_sat};
use crate::narrow::gjk::{Obb, distance};

/// The AABB `obb` sweeps through along `dir` over `max`.
pub(crate) fn swept_aabb(obb: &Obb, dir: Vec3, max: f32) -> Aabb {
    let [ax, ay, az] = obb.axes();
    let e = (ax * obb.half.x).abs() + (ay * obb.half.y).abs() + (az * obb.half.z).abs();
    let start = Aabb::from_center_half(obb.center, e);
    start.union(Aabb::from_center_half(obb.center + dir * max, e))
}

fn hit(swept: Swept) -> Option<ShapeHit> {
    match swept {
        Swept::Hit(t, normal, point) => Some(ShapeHit { t, point, normal, feature: u32::MAX }),
        Swept::Miss | Swept::Overlap => None,
    }
}

impl Geom {
    /// `obb` swept along unit `dir`; `None` for a miss and for an initial overlap.
    pub(crate) fn sweep_box(&self, obb: &Obb, dir: Vec3, max: f32) -> Option<ShapeHit> {
        match self {
            Geom::Sphere { center, radius } => hit(cast_box_convex(obb, dir, max, center, *radius)),
            Geom::Capsule { a, b, radius, .. } => hit(cast_box_convex(obb, dir, max, &[*a, *b], *radius)),
            Geom::Box(other) => hit(cast_box_convex(obb, dir, max, other, 0.0)),
            Geom::Mesh { mesh, position, rotation, scale, convex: true } => {
                if let Some(hull) = self.cooked_hull() {
                    return hull.sweep_hit(&Moved::obb(obb), dir, max);
                }
                let hull = Hull { mesh, position: *position, rotation: *rotation, scale: *scale };
                hit(cast_box_convex(obb, dir, max, &hull, 0.0))
            }
            Geom::Mesh { mesh, position, rotation, scale, convex: false } => {
                let flips = scale.x * scale.y * scale.z < 0.0;
                let mut tris = Vec::new();
                mesh_candidates(mesh, *position, *rotation, *scale, &swept_aabb(obb, dir, max), |t| tris.push(t));
                sweep_box_triangles(obb, dir, max, tris.into_iter().map(|t| if flips { [t[0], t[2], t[1]] } else { t }))
            }
        }
    }
}

/// PhysX BV4 `boxSweepVsMesh`'s `triBoxSweep` loop over world-space triangles: the reach
/// shrinks as hits land (the SAT runs on `dir · reach`), one initial overlap ends the collider.
pub(crate) fn sweep_box_triangles(obb: &Obb, dir: Vec3, max: f32, tris: impl IntoIterator<Item = [Vec3; 3]>) -> Option<ShapeHit> {
    let inv = obb.rotation.conjugate();
    let local_dir = inv.rotate(dir);
    let one_over_original = Vec3 { x: 1.0 / local_dir.x, y: 1.0 / local_dir.y, z: 1.0 / local_dir.z };
    let offset = obb.center.dot(dir);
    let mut reach = max;
    let mut best: Option<[Vec3; 3]> = None;
    for tri in tris {
        let tri_min = tri[0].dot(dir).min(tri[1].dot(dir)).min(tri[2].dot(dir));
        if tri_min >= offset + reach + obb_reach(obb, dir) {
            continue;
        }
        let local = tri.map(|v| inv.rotate(v - obb.center));
        let one_over = one_over_original * (1.0 / reach);
        if let Some(f) = tri_box_sweep_sat(&local, obb.half, local_dir * reach, one_over, 1.0, true) {
            reach *= f;
            best = Some(tri);
            if reach == 0.0 {
                return None;
            }
        }
    }
    let tri = best?;
    let moved = Obb { center: obb.center + dir * reach, ..*obb };
    let (_, _, point) = distance(&moved, &tri);
    let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
    Some(ShapeHit { t: reach, point, normal: n, feature: u32::MAX })
}

/// How far the box reaches ahead of its centre along `dir` (BV4 folds this into `mOffset`).
fn obb_reach(obb: &Obb, dir: Vec3) -> f32 {
    let [ax, ay, az] = obb.axes();
    ax.dot(dir).abs() * obb.half.x + ay.dot(dir).abs() * obb.half.y + az.dot(dir).abs() * obb.half.z
}
