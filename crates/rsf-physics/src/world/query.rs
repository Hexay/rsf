//! `Physics.Raycast` / `SphereCast` / `Overlap*` / `Check*` over the whole world.

use super::{ColliderRef, Hit, PhysicsWorld, QueryFilter};
use crate::layers::layer;
use crate::math::unity::normalized_managed;
use crate::math::{Quat, Vec3};
use crate::narrow::gjk::Obb;
use crate::shape::{Collider, ShapeHit, Volume};

/// Nearest hit only, or one hit per collider (`RaycastAll` semantics).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Collect {
    Nearest,
    All,
}

struct Sink<'a> {
    collect: Collect,
    /// The query's `maxDistance`; narrow phases may reach past it (scaled meshes: `1e-3`).
    max: f32,
    reach: f32,
    out: &'a mut Vec<Hit>,
    /// `DynamicSet::tie_order` of the collider being recorded and of the nearest so far.
    part: Option<(u64, bool)>,
    best_part: Option<(u64, bool)>,
}

impl Sink<'_> {
    /// Hits past `max` are dropped: vanilla's `Physics.Raycast` returns none even where the mesh
    /// midphase reached them (oracle: out/physics/25675327/edge-probes.bin, docs/physics/PHYSICS.md).
    fn record(&mut self, hit: ShapeHit, collider: ColliderRef, layer: u8, owner: u64) {
        if hit.t > self.max {
            return;
        }
        let triangle = (hit.feature != u32::MAX).then_some(hit.feature);
        let hit = Hit {
            distance: hit.t,
            point: hit.point,
            normal: hit.normal,
            collider,
            layer,
            owner,
            triangle,
        };
        match self.collect {
            Collect::All => self.out.push(hit),
            Collect::Nearest => {
                let tie = |b: &Hit| hit.distance == b.distance && hit.owner == b.owner && hit.owner != 0;
                let wins = self.out.first().is_none_or(|b| {
                    hit.distance < b.distance || (tie(b) && super::dynamic::part_wins_tie(self.best_part, self.part))
                });
                if wins {
                    self.out.clear();
                    self.out.push(hit);
                    self.reach = hit.distance;
                    self.best_part = self.part;
                }
            }
        }
    }
}

fn narrow(c: &Collider, radius: f32, origin: Vec3, dir: Vec3, reach: f32) -> Option<ShapeHit> {
    if radius == 0.0 {
        c.geom.raycast(origin, dir, reach)
    } else {
        c.geom.sweep_sphere(radius, origin, dir, reach)
    }
}

impl PhysicsWorld {
    /// `Physics.Raycast`: the nearest hit within `max_distance`. `direction` is normalised as
    /// `new Ray(origin, direction)` does; a ray starting inside a collider does not hit it.
    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        filter: &QueryFilter,
    ) -> Option<Hit> {
        self.cast_one(origin, direction, 0.0, max_distance, filter)
    }

    /// `Physics.RaycastAll`: one hit per collider, unordered.
    pub fn raycast_all(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        filter: &QueryFilter,
        out: &mut Vec<Hit>,
    ) {
        self.cast(
            origin,
            direction,
            0.0,
            max_distance,
            filter,
            Collect::All,
            out,
        );
    }

    /// `Physics.SphereCast`: a sphere already overlapping a collider at the start does not hit it.
    pub fn spherecast(
        &self,
        origin: Vec3,
        direction: Vec3,
        radius: f32,
        max_distance: f32,
        filter: &QueryFilter,
    ) -> Option<Hit> {
        self.cast_one(origin, direction, radius, max_distance, filter)
    }

    pub fn spherecast_all(
        &self,
        origin: Vec3,
        direction: Vec3,
        radius: f32,
        max_distance: f32,
        filter: &QueryFilter,
        out: &mut Vec<Hit>,
    ) {
        self.cast(
            origin,
            direction,
            radius,
            max_distance,
            filter,
            Collect::All,
            out,
        );
    }

    fn cast_one(
        &self,
        origin: Vec3,
        direction: Vec3,
        radius: f32,
        max: f32,
        filter: &QueryFilter,
    ) -> Option<Hit> {
        let mut out = Vec::with_capacity(1);
        self.cast(
            origin,
            direction,
            radius,
            max,
            filter,
            Collect::Nearest,
            &mut out,
        );
        out.pop()
    }

    #[allow(clippy::too_many_arguments)]
    fn cast(
        &self,
        origin: Vec3,
        direction: Vec3,
        radius: f32,
        max: f32,
        filter: &QueryFilter,
        collect: Collect,
        out: &mut Vec<Hit>,
    ) {
        let dir = normalized_managed(direction);
        if dir == Vec3::ZERO || !origin.is_finite() || max.is_nan() || max < 0.0 {
            return;
        }
        let max = if max.is_finite() { max } else { f32::MAX };
        let mut sink = Sink {
            collect,
            max,
            reach: max,
            out,
            part: None,
            best_part: None,
        };
        // TODO: PhysX's pruner order. The heightfield sweep depends on the distance an earlier hit
        // shrank: terrain-first is right for the heli checks, not for 5 hf probes (PHYSICS.md).
        if filter.sees_terrain()
            && let Some(t) = &self.terrain
            && let Some(hit) = t.heightfield().cast(radius, origin, dir, sink.reach)
        {
            sink.record(hit, ColliderRef::Terrain, layer::TERRAIN, 0);
        }
        if filter.mask & self.static_layers != 0 {
            self.static_bvh.ray(origin, dir, sink.reach, radius, |i, _| {
                let c = &self.statics[i as usize];
                if !filter.accepts(c.layer, c.owner) {
                    return None;
                }
                let hit = narrow(c, radius, origin, dir, sink.reach)?;
                sink.record(hit, ColliderRef::Static(i), c.layer, c.owner);
                (collect == Collect::Nearest).then_some(sink.reach)
            });
        }
        let dynamic = self.read_dynamic();
        for (handle, c) in dynamic.near_ray(origin, dir, sink.reach, radius, filter.mask) {
            if filter.accepts(c.layer, c.owner)
                && let Some(hit) = narrow(c, radius, origin, dir, sink.reach)
            {
                sink.part = dynamic.tie_order(handle);
                sink.record(hit, ColliderRef::Dynamic(handle), c.layer, c.owner);
            }
        }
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
                if !stop && filter.accepts(c.layer, c.owner) && c.geom.overlaps(volume) {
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
        false
    }
}
