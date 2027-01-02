//! `Physics.Overlap*` / `Check*` over the whole world.

use super::pruner::{Leaf, NodeTest};
use super::{ColliderRef, DynamicSet, PhysicsWorld, QueryFilter};
use crate::math::{Quat, Vec3};
use crate::narrow::gjk::Obb;
use crate::shape::{Owner, Volume};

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
        self.scan(volume, &NodeTest::query(volume), filter, found)
    }

    /// A trigger's contacts from the simulation step: an overlap that is not a query (no
    /// transform sync, not in `query_count`).
    pub fn trigger_overlap(&self, volume: &Volume, filter: &QueryFilter, out: &mut Vec<ColliderRef>) {
        self.scan(volume, &NodeTest::bounds(volume), filter, |r| {
            out.push(r);
            false
        });
    }

    fn scan(
        &self,
        volume: &Volume,
        test: &NodeTest,
        filter: &QueryFilter,
        mut found: impl FnMut(ColliderRef) -> bool,
    ) -> bool {
        self.scan_pruners(volume, test, filter, &mut |r, _| found(r)) || self.overlap_triggers(volume, test, filter, &mut found)
    }

    /// PhysX's scene overlap (NpSceneQueries.cpp:766-806): the static pruner, then the
    /// dynamic pruner's bodies; `found` gets each collider with its owner (terrain: 0) until it
    /// returns `true`. With the world's tree the static pruner is terrain, map statics and entity
    /// colliders off a Rigidbody in BVHPruner::overlap order, then statics the tree doesn't hold;
    /// without one: terrain, statics, entity colliders in slot order.
    pub(crate) fn scan_pruners(&self, volume: &Volume, test: &NodeTest, filter: &QueryFilter, found: &mut impl FnMut(ColliderRef, Owner) -> bool) -> bool {
        let query = test.lookup(volume);
        let statics = filter.mask & self.static_layers != 0;
        let dynamic = self.read_dynamic();
        let Some(tree) = dynamic.static_tree() else {
            drop(dynamic);
            return self.scan_untreed(volume, test, filter, found);
        };
        let terrain = filter.sees_terrain() && self.terrain.as_ref().is_some_and(|t| t.heightfield().overlaps(volume));
        let static_hit = |i: u32| {
            let c = &self.statics[i as usize];
            (statics && filter.accepts(c.layer, c.owner) && self.static_live(i) && c.geom.overlaps(volume)).then_some(c.owner)
        };
        let mut stop = false;
        let mut visit = |leaf| {
            stop = match leaf {
                Leaf::Terrain => terrain && found(ColliderRef::Terrain, 0),
                Leaf::Static(i) => static_hit(i).is_some_and(|o| found(ColliderRef::Static(i), o)),
                Leaf::Entity(i) => dynamic.live(i).is_some_and(|(h, c)| {
                    !dynamic.on_body(h) && filter.accepts(c.layer, c.owner) && c.geom.overlaps(volume) && found(ColliderRef::Dynamic(h), c.owner)
                }),
                Leaf::Inner | Leaf::Skip => false,
            };
            stop
        };
        if statics || terrain || dynamic.tree_sees(filter.mask) {
            tree.walk_overlap(filter.mask, test, &mut visit);
        }
        if stop {
            return true;
        }
        // TODO(exact): statics the dump doesn't place sit somewhere in vanilla's tree, not after it.
        if statics {
            self.outside_masks.query(&self.static_bvh, filter.mask, &query, |i| {
                if !stop && tree.outside[i as usize] && let Some(o) = static_hit(i) && test.admits(&self.statics[i as usize]) {
                    stop = found(ColliderRef::Static(i), o);
                }
            });
        }
        if stop {
            return true;
        }
        dynamic.near_box(&query, filter.mask).into_iter().any(|(h, c)| {
            dynamic.on_body(h) && filter.accepts(c.layer, c.owner) && c.geom.overlaps(volume) && test.admits(c) && found(ColliderRef::Dynamic(h), c.owner)
        })
    }

    fn scan_untreed(&self, volume: &Volume, test: &NodeTest, filter: &QueryFilter, found: &mut impl FnMut(ColliderRef, Owner) -> bool) -> bool {
        if filter.sees_terrain()
            && let Some(t) = &self.terrain
            && t.heightfield().overlaps(volume)
            && found(ColliderRef::Terrain, 0)
        {
            return true;
        }
        let query = test.lookup(volume);
        let mut stop = false;
        if filter.mask & self.static_layers != 0 {
            self.static_masks.query(&self.static_bvh, filter.mask, &query, |i| {
                let c = &self.statics[i as usize];
                if !stop && filter.accepts(c.layer, c.owner) && self.static_live(i) && c.geom.overlaps(volume) && test.admits(c) {
                    stop = found(ColliderRef::Static(i), c.owner);
                }
            });
        }
        if stop {
            return true;
        }
        self.read_dynamic().near_box(&query, filter.mask).into_iter().any(|(h, c)| {
            filter.accepts(c.layer, c.owner) && c.geom.overlaps(volume) && test.admits(c) && found(ColliderRef::Dynamic(h), c.owner)
        })
    }
}
