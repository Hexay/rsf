//! `Physics.Overlap*` / `Check*` over the whole world.

use super::{ColliderRef, DynamicSet, PhysicsWorld, QueryFilter};
use crate::math::{Quat, Vec3};
use crate::narrow::gjk::Obb;
use crate::shape::Volume;

impl PhysicsWorld {
    /// How many queries (casts, overlaps) ran: each is a `Physics.SyncTransforms` in vanilla,
    /// whose `autoSyncTransforms` is on (rsf-server `item_physics::pose_sync`).
    pub fn query_count(&self) -> u64 {
        self.queries.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Also the query's transform sync of the static pruner (`autoSyncTransforms`) and `flushUpdates`
    /// of the dynamic one.
    pub(super) fn count_query(&self) {
        self.queries.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if self.read_dynamic().static_moves_pending() {
            self.write_dynamic(DynamicSet::flush_static_moves);
        }
        self.read_dynamic().flush_queries();
    }

    /// `Physics.Overlap*`: every collider `volume` touches. The terrain counts only where the
    /// volume meets its surface.
    pub fn overlap(&self, volume: &Volume, filter: &QueryFilter, out: &mut Vec<ColliderRef>) {
        self.overlap_until(volume, filter, |r| {
            out.push(r);
            false
        });
    }

    /// `Physics.Check*`: whether `volume` touches anything.
    pub fn check(&self, volume: &Volume, filter: &QueryFilter) -> bool {
        self.overlap_until(volume, filter, |_| true)
    }

    pub fn check_sphere(&self, center: Vec3, radius: f32, filter: &QueryFilter) -> bool {
        self.check(&Volume::Sphere { center, radius }, filter)
    }

    pub fn check_capsule(&self, a: Vec3, b: Vec3, radius: f32, filter: &QueryFilter) -> bool {
        self.check(&Volume::Capsule { a, b, radius }, filter)
    }

    pub fn check_box(
        &self,
        center: Vec3,
        half_extents: Vec3,
        rotation: Quat,
        filter: &QueryFilter,
    ) -> bool {
        self.check(
            &Volume::Box(Obb {
                center,
                rotation,
                half: half_extents,
            }),
            filter,
        )
    }

    pub fn overlap_sphere(
        &self,
        center: Vec3,
        radius: f32,
        filter: &QueryFilter,
        out: &mut Vec<ColliderRef>,
    ) {
        self.overlap(&Volume::Sphere { center, radius }, filter, out);
    }

    /// Calls `found` per overlapping collider until it returns `true`; returns whether it did.
    fn overlap_until(
        &self,
        volume: &Volume,
        filter: &QueryFilter,
        found: impl FnMut(ColliderRef) -> bool,
    ) -> bool {
        self.count_query();
        self.scan(volume, filter, found)
    }

    /// A trigger's contacts from the simulation step: an overlap that is not a query (no
    /// transform sync, not in `query_count`).
    pub fn trigger_overlap(&self, volume: &Volume, filter: &QueryFilter, out: &mut Vec<ColliderRef>) {
        self.scan(volume, filter, |r| {
            out.push(r);
            false
        });
    }

    fn scan(
        &self,
        volume: &Volume,
        filter: &QueryFilter,
        mut found: impl FnMut(ColliderRef) -> bool,
    ) -> bool {
        if filter.sees_terrain()
            && let Some(t) = &self.terrain
            && t.heightfield().overlaps(volume)
            && found(ColliderRef::Terrain)
        {
            return true;
        }
        let query = volume.aabb();
        let mut stop = false;
        if filter.mask & self.static_layers != 0 {
            self.static_bvh.query(&query, |i| {
                let c = &self.statics[i as usize];
                if !stop && filter.accepts(c.layer, c.owner) && self.static_live(i) && c.geom.overlaps(volume) {
                    stop = found(ColliderRef::Static(i));
                }
            });
        }
        if stop {
            return true;
        }
        let dynamic = self.read_dynamic();
        for (handle, c) in dynamic.near_box(&query, filter.mask) {
            if filter.accepts(c.layer, c.owner)
                && c.geom.overlaps(volume)
                && found(ColliderRef::Dynamic(handle))
            {
                return true;
            }
        }
        drop(dynamic);
        self.overlap_triggers(volume, filter, &mut found)
    }
}
