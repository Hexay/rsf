//! The dynamic grid's ray walk.

use super::{CELL, DynamicHandle, DynamicSet, MAX_CELLS, cell_of};
use crate::math::{Vec3, inverse_dir};
use crate::shape::Collider;

impl DynamicSet {
    /// Live colliders on a layer of `mask` in the cells a ray inflated by `inflate` crosses within
    /// `max`, each once (others may come with them).
    pub(crate) fn near_ray(&self, origin: Vec3, dir: Vec3, max: f32, inflate: f32, mask: i32) -> Vec<(DynamicHandle, &Collider)> {
        let Some(extent) = self.extent.map(|e| e.expand(inflate)) else {
            return Vec::new();
        };
        let inv = inverse_dir(dir);
        let Some(enter) = extent.ray_entry(origin, inv, max) else {
            return Vec::new();
        };
        // Exit of the extent along the ray: the entry of the reversed ray from far away.
        let far = max.min(enter + extent.extent().length() + 1.0);
        let start = origin + dir * enter;
        let ring = (inflate / CELL).ceil() as i32;
        let (mut cx, mut cz) = (cell_of(start.x), cell_of(start.z));
        let axis = |d: f32, p: f32, c: i32| -> (i32, f32, f32) {
            if d > 0.0 {
                (1, (c.saturating_add(1) as f32 * CELL - p) / d, CELL / d)
            } else if d < 0.0 {
                (-1, (c as f32 * CELL - p) / d, -CELL / d)
            } else {
                (0, f32::INFINITY, f32::INFINITY)
            }
        };
        let (sx, mut tx, dtx) = axis(dir.x, start.x, cx);
        let (sz, mut tz, dtz) = axis(dir.z, start.z, cz);
        let span = far - enter;
        let mut ids = Vec::new();
        // Saturating: an entity far out (a client can put one at 1e30) puts the walk at the edge
        // of i32 cell space (tools/fuzz).
        for _ in 0..MAX_CELLS {
            for dz in -ring..=ring {
                for dx in -ring..=ring {
                    if let Some(list) = self.grid.get(&(cx.saturating_add(dx), cz.saturating_add(dz))).filter(|l| l.sees(mask)) {
                        ids.extend_from_slice(&list.ids);
                    }
                }
            }
            if tx.min(tz) > span {
                break;
            }
            if tx < tz {
                (cx, tx) = (cx.saturating_add(sx), tx + dtx);
            } else {
                (cz, tz) = (cz.saturating_add(sz), tz + dtz);
            }
        }
        self.resolve(ids, |_| true)
    }

    /// The body colliders a ray (`radius` 0) or sphere sweep from `dist` meets, in the dynamic pruner's
    /// order (`Bodies::cast`); `hit` may shrink the distance.
    pub(crate) fn cast_bodies(&self, origin: Vec3, dir: Vec3, dist: f32, radius: f32, mut hit: impl FnMut(DynamicHandle, &Collider, &mut f32)) {
        self.bodies.cast(origin, dir, dist, radius, |index, d| {
            if let Some(s) = self.slots.get(index as usize).and_then(Option::as_ref) {
                hit(DynamicHandle { index: index as u32, generation: s.generation }, &s.collider, d);
            }
        });
    }
}
