//! `Physics.BoxCast` against the heightfield.

use super::Heightfield;
use crate::math::Vec3;
use crate::narrow::box_cast::{Swept, cast_box_convex};
use crate::narrow::gjk::Obb;
use crate::shape::ShapeHit;
use crate::shape::sweep_box::swept_aabb;

impl Heightfield {
    /// PhysX `sweepBox_HeightFieldGeom` (`BoxTraceSegmentReport`): per triangle under the swept
    /// bounds, back faces culled (`n·motion >= 0`), GJK cast; any initial overlap ends the sweep
    /// as a distance-0 hit, which Unity drops.
    pub(crate) fn sweep_box(&self, obb: &Obb, dir: Vec3, max: f32) -> Option<ShapeHit> {
        let mut best: Option<ShapeHit> = None;
        let overlap = self.any_cell(&swept_aabb(obb, dir, max), |x, z| {
            for tri in self.triangles(x, z) {
                if (tri[1] - tri[0]).cross(tri[2] - tri[0]).dot(dir) >= 0.0 {
                    continue;
                }
                match cast_box_convex(obb, dir, max, &tri, 0.0) {
                    Swept::Overlap => return true,
                    Swept::Hit(t, normal, point) if best.is_none_or(|b| t < b.t) => {
                        best = Some(ShapeHit { t, point, normal, feature: u32::MAX });
                    }
                    _ => {}
                }
            }
            false
        });
        if overlap { None } else { best }
    }
}
