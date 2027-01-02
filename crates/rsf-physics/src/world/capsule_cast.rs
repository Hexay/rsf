//! `Physics.CapsuleCastNonAlloc` over the world's colliders, as far as whether it finds any.

use super::{ColliderRef, PhysicsWorld, QueryFilter};
use crate::math::Vec3;
use crate::math::unity::normalized_managed;
use crate::shape::capsule_sweep::CapsuleSweep;
use crate::shape::{Owner, Volume};

impl PhysicsWorld {
    /// Whether the capsule `a`-`b` moved along `direction` meets a collider, one it touches at the start included.
    // TODO(exact): the terrain is not swept; no caller's mask has it
    pub fn capsule_cast_any(&self, a: Vec3, b: Vec3, radius: f32, direction: Vec3, max_distance: f32, filter: &QueryFilter) -> bool {
        self.count_query();
        let dir = normalized_managed(direction);
        if dir == Vec3::ZERO || !a.is_finite() || !b.is_finite() || max_distance.is_nan() || max_distance < 0.0 {
            return false;
        }
        let sweep = CapsuleSweep { a, b, radius, dir, max: max_distance };
        let query = sweep.bounds();
        let mut met = false;
        if filter.mask & self.static_layers != 0 {
            self.static_masks.query(&self.static_bvh, filter.mask, &query, |i| {
                let c = &self.statics[i as usize];
                met = met || filter.accepts(c.layer, c.owner) && self.static_live(i) && c.geom.meets_capsule_sweep(&sweep);
            });
        }
        met || self.read_dynamic().near_box(&query, filter.mask).into_iter().any(|(_, c)| filter.accepts(c.layer, c.owner) && c.geom.meets_capsule_sweep(&sweep))
    }

    /// Every collider that capsule meets, with its owner (terrain and map statics: 0). An upright capsule meets the
    /// terrain with an end first, a heightfield having no overhang: both ends are swept for it.
    // TODO(exact): PhysX's order of the hits; here terrain, statics, entities.
    pub fn capsule_cast_all(&self, a: Vec3, b: Vec3, radius: f32, direction: Vec3, max_distance: f32, filter: &QueryFilter) -> Vec<(ColliderRef, Owner)> {
        self.count_query();
        let mut out = Vec::new();
        let dir = normalized_managed(direction);
        if dir == Vec3::ZERO || !a.is_finite() || !b.is_finite() || max_distance.is_nan() || max_distance < 0.0 {
            return out;
        }
        let sweep = CapsuleSweep { a, b, radius, dir, max: max_distance };
        let query = sweep.bounds();
        if filter.sees_terrain()
            && let Some(h) = self.terrain.as_ref().map(|t| t.heightfield())
            && (h.overlaps(&Volume::Capsule { a, b, radius }) || [a, b].into_iter().any(|end| h.cast(radius, end, dir, max_distance).is_some()))
        {
            out.push((ColliderRef::Terrain, 0));
        }
        if filter.mask & self.static_layers != 0 {
            self.static_masks.query(&self.static_bvh, filter.mask, &query, |i| {
                let c = &self.statics[i as usize];
                if filter.accepts(c.layer, c.owner) && self.static_live(i) && c.geom.meets_capsule_sweep(&sweep) {
                    out.push((ColliderRef::Static(i), c.owner));
                }
            });
        }
        let dynamic = self.read_dynamic();
        let near = dynamic.near_box(&query, filter.mask).into_iter();
        out.extend(near.filter(|(_, c)| filter.accepts(c.layer, c.owner) && c.geom.meets_capsule_sweep(&sweep)).map(|(h, c)| (ColliderRef::Dynamic(h), c.owner)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Quat, v3};
    use crate::narrow::gjk::Obb;
    use crate::shape::{Collider, Geom};

    const UP: Vec3 = v3(0.0, 1.0, 0.0);
    const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);

    /// Whether an upright capsule at the origin, radius 0.5, meets a box at `center` within 4 m forward.
    fn meets(center: Vec3, dir: Vec3) -> bool {
        let geom = Geom::Box(Obb { center, rotation: Quat::IDENTITY, half: v3(1.0, 1.0, 0.001) });
        let world = PhysicsWorld::new(None, vec![Collider { geom, layer: 21, owner: 0, px: None }]);
        world.capsule_cast_any(UP * -0.5, UP * 0.5, 0.5, dir, 4.0, &QueryFilter::mask(1 << 21))
    }

    #[test]
    fn a_capsule_lists_each_collider_with_its_owner() {
        let at = |z: f32, owner| Collider { geom: Geom::Box(Obb { center: v3(0.0, 0.0, z), rotation: Quat::IDENTITY, half: v3(1.0, 1.0, 0.1) }), layer: 21, owner, px: None };
        let world = PhysicsWorld::new(None, vec![at(2.0, 7), at(3.0, 8), at(9.0, 9)]);
        let mut owners: Vec<_> = world.capsule_cast_all(UP * -0.5, UP * 0.5, 0.5, FORWARD, 4.0, &QueryFilter::mask(1 << 21)).into_iter().map(|h| h.1).collect();
        owners.sort_unstable();
        assert_eq!(owners, [7, 8]);
    }

    #[test]
    fn a_capsule_meets_what_its_edge_grazes() {
        assert!(meets(v3(1.4995, 0.0, 2.123), FORWARD), "by half a millimetre");
        assert!(!meets(v3(1.5005, 0.0, 2.123), FORWARD), "beside");
        assert!(meets(v3(0.0, 0.0, 4.4), FORWARD) && !meets(v3(0.0, 0.0, 4.6), FORWARD), "its front goes 4.5 m");
        assert!(meets(v3(0.0, 1.9, 2.0), FORWARD) && !meets(v3(0.0, 2.1, 2.0), FORWARD), "the round end");
        assert!(meets(v3(0.0, 0.0, 0.2), FORWARD), "touched at the start");
        assert!(!meets(v3(0.0, 0.0, -2.0), FORWARD), "behind");
        assert!(!meets(v3(0.0, 0.0, 0.2), Vec3::ZERO), "no direction");
    }
}
