//! `Physics.BoxCast` / `BoxCastAll` over the whole world. Per-collider narrowphase:
//! `Geom::sweep_box`; a collider the box overlaps at the start is not reported (Unity drops
//! PhysX's distance-0 hits), even where the box would meet another part of it later.

use super::{ColliderRef, Hit, PhysicsWorld, QueryFilter};
use crate::layers::layer;
use crate::math::unity::normalized_managed;
use crate::math::{Quat, Vec3};
use crate::narrow::gjk::Obb;
use crate::shape::ShapeHit;
use crate::shape::sweep_box::swept_aabb;

fn to_hit(h: ShapeHit, collider: ColliderRef, layer: u8, owner: u64) -> Hit {
    Hit {
        distance: h.t,
        point: h.point,
        normal: h.normal,
        collider,
        layer,
        owner,
        triangle: (h.feature != u32::MAX).then_some(h.feature),
    }
}

impl PhysicsWorld {
    /// `Physics.BoxCast(center, halfExtents, direction, out hit, orientation, maxDistance, mask)`:
    /// the nearest hit (first found on an exact tie).
    pub fn box_cast(&self, center: Vec3, half_extents: Vec3, direction: Vec3, rotation: Quat, max_distance: f32, filter: &QueryFilter) -> Option<Hit> {
        let mut out = Vec::new();
        self.box_cast_all(center, half_extents, direction, rotation, max_distance, filter, &mut out);
        out.into_iter().reduce(|a, b| if b.distance < a.distance { b } else { a })
    }

    /// `Physics.BoxCastAll`: one hit per collider, unordered.
    #[allow(clippy::too_many_arguments)]
    pub fn box_cast_all(&self, center: Vec3, half_extents: Vec3, direction: Vec3, rotation: Quat, max_distance: f32, filter: &QueryFilter, out: &mut Vec<Hit>) {
        self.count_query();
        let dir = normalized_managed(direction);
        if dir == Vec3::ZERO || !center.is_finite() || max_distance.is_nan() || max_distance < 0.0 {
            return;
        }
        let max = if max_distance.is_finite() { max_distance } else { f32::MAX };
        let obb = Obb { center, rotation, half: half_extents };
        let query = swept_aabb(&obb, dir, max);
        if filter.sees_terrain()
            && let Some(t) = &self.terrain
            && let Some(h) = t.heightfield().sweep_box(&obb, dir, max)
            && h.t <= max
        {
            out.push(to_hit(h, ColliderRef::Terrain, layer::TERRAIN, 0));
        }
        if filter.mask & self.static_layers != 0 {
            self.static_masks.query(&self.static_bvh, filter.mask, &query, |i| {
                let c = &self.statics[i as usize];
                if filter.accepts(c.layer, c.owner)
                    && self.static_live(i)
                    && let Some(h) = c.geom.sweep_box(&obb, dir, max)
                {
                    out.push(to_hit(h, ColliderRef::Static(i), c.layer, c.owner));
                }
            });
        }
        for (handle, c) in self.read_dynamic().near_box(&query, filter.mask) {
            if filter.accepts(c.layer, c.owner)
                && let Some(h) = c.geom.sweep_box(&obb, dir, max)
            {
                out.push(to_hit(h, ColliderRef::Dynamic(handle), c.layer, c.owner));
            }
        }
        for (r, h, layer, owner) in self.sweep_triggers(filter, &query, |c| c.geom.sweep_box(&obb, dir, max)) {
            out.push(to_hit(h, r, layer, owner));
        }
    }
}
