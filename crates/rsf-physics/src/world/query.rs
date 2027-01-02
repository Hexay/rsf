//! `Physics.Raycast` / `SphereCast` over the whole world.

use super::dynamic::{DynamicHandle, DynamicSet};
use super::pruner::Leaf;
use super::{ColliderRef, Hit, PhysicsWorld, QueryFilter};
use crate::layers::layer;
use crate::math::Vec3;
use crate::math::unity::normalized_managed;
use crate::shape::{Collider, ShapeHit};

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
    trace: Option<Vec<Visit>>,
    /// `queriesHitBackfaces`: mesh back faces hit too.
    backfaces: bool,
}

impl Sink<'_> {
    fn visit(&mut self, c: ColliderRef, t: f32) {
        if let Some(v) = &mut self.trace {
            v.push((c, self.reach, t));
        }
    }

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

fn narrow(c: &Collider, radius: f32, origin: Vec3, dir: Vec3, reach: f32, backfaces: bool) -> Option<ShapeHit> {
    if radius == 0.0 {
        c.geom.raycast(origin, dir, reach, backfaces)
    } else {
        c.geom.sweep_sphere(radius, origin, dir, reach)
    }
}

fn cast_entity(dynamic: &DynamicSet, (handle, c): (DynamicHandle, &Collider), filter: &QueryFilter, radius: f32, origin: Vec3, dir: Vec3, sink: &mut Sink) {
    if filter.accepts(c.layer, c.owner)
        && let Some(hit) = narrow(c, radius, origin, dir, sink.reach, sink.backfaces)
    {
        sink.part = dynamic.tie_order(handle);
        sink.record(hit, ColliderRef::Dynamic(handle), c.layer, c.owner);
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
        self.cast(origin, direction, 0.0, max_distance, filter, Collect::All, out, false, false);
    }

    /// [`Self::raycast`] under `Physics.queriesHitBackfaces = true`: meshes hit on either side.
    pub fn raycast_backfaces(&self, origin: Vec3, direction: Vec3, max_distance: f32, filter: &QueryFilter) -> Option<Hit> {
        let mut out = Vec::with_capacity(1);
        self.cast(origin, direction, 0.0, max_distance, filter, Collect::Nearest, &mut out, false, true);
        out.pop()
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
        self.cast(origin, direction, radius, max_distance, filter, Collect::All, out, false, false);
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
        self.cast(origin, direction, radius, max, filter, Collect::Nearest, &mut out, false, false);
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
        trace: bool,
        backfaces: bool,
    ) -> Option<Vec<Visit>> {
        self.count_query();
        let dir = normalized_managed(direction);
        if dir == Vec3::ZERO || !origin.is_finite() || max.is_nan() || max < 0.0 {
            return None;
        }
        let max = if max.is_finite() { max } else { f32::MAX };
        let mut sink = Sink {
            collect,
            max,
            reach: max,
            out,
            part: None,
            best_part: None,
            trace: trace.then(Vec::new),
            backfaces,
        };
        let dynamic = self.read_dynamic();
        self.cast_pruned(&dynamic, filter, radius, origin, dir, &mut sink);
        // NpSceneQueries.cpp:736-738: a sweep's distance is clamped to PX_MAX_SWEEP_DISTANCE.
        let start = if radius > 0.0 { sink.reach.min(1e8) } else { sink.reach };
        dynamic.cast_bodies(origin, dir, start, radius, |handle, c, d| {
            cast_entity(&dynamic, (handle, c), filter, radius, origin, dir, &mut sink);
            if sink.collect == Collect::Nearest {
                *d = d.min(sink.reach);
            }
        });
        let reach = sink.reach;
        for (r, hit, layer, owner) in self.cast_triggers(filter, |c| narrow(c, radius, origin, dir, reach, backfaces), origin, dir, reach, radius) {
            sink.part = None;
            sink.record(hit, r, layer, owner);
        }
        sink.trace
    }

    /// The terrain's hit if it is the nearest of the static pruner's along unit `dir`, taken as given (a WheelCollider's
    /// suspension ray never was a managed `Ray`); triggers and bodies are not seen.
    pub fn raycast_terrain_in_order(&self, origin: Vec3, dir: Vec3, max: f32, filter: &QueryFilter) -> Option<Hit> {
        self.count_query();
        let mut out = Vec::with_capacity(1);
        let mut sink = Sink { collect: Collect::Nearest, max, reach: max, out: &mut out, part: None, best_part: None, trace: None, backfaces: false };
        self.cast_pruned(&self.read_dynamic(), filter, 0.0, origin, dir, &mut sink);
        out.pop().filter(|h| h.collider == ColliderRef::Terrain)
    }

    /// The static pruner's part of a cast: terrain, statics, entity colliders off a Rigidbody.
    fn cast_pruned(&self, dynamic: &DynamicSet, filter: &QueryFilter, radius: f32, origin: Vec3, dir: Vec3, sink: &mut Sink) {
        let statics = filter.mask & self.static_layers != 0;
        // The heightfield sweep depends on the distance an earlier hit shrank: vanilla's tree
        // order decides (PHYSICS.md § Native oracle); without a tree the terrain goes first.
        let tree = dynamic.static_tree();
        if let Some(tree) = tree {
            tree.walk(filter.mask, origin, dir, radius, sink.reach, |leaf| match leaf {
                Leaf::Terrain => self.cast_terrain(filter, radius, origin, dir, sink),
                Leaf::Static(i) if statics => self.cast_static(i, filter, radius, origin, dir, sink),
                Leaf::Entity(i) => dynamic.live(i).and_then(|collider| {
                    cast_entity(dynamic, collider, filter, radius, origin, dir, sink);
                    (sink.collect == Collect::Nearest).then_some(sink.reach)
                }),
                _ => None,
            });
        } else {
            self.cast_terrain(filter, radius, origin, dir, sink);
        }
        let outside = tree.map(|t| &t.outside);
        if statics {
            let masks = if outside.is_some() { &self.outside_masks } else { &self.static_masks };
            masks.ray(&self.static_bvh, filter.mask, origin, dir, sink.reach, radius, |i, _| {
                if outside.is_some_and(|o| !o[i as usize]) {
                    return None;
                }
                self.cast_static(i, filter, radius, origin, dir, sink)
            });
        }
        if tree.is_none() {
            // TODO(exact): without the world's tree, entity colliders off a Rigidbody come in slot order.
            for (handle, c) in dynamic.near_ray(origin, dir, sink.reach, radius, filter.mask) {
                if !dynamic.on_body(handle) {
                    cast_entity(dynamic, (handle, c), filter, radius, origin, dir, sink);
                }
            }
        }
    }

    /// The terrain's hit into `sink`; the shrunk reach when it records one and `sink` keeps the nearest.
    fn cast_terrain(&self, filter: &QueryFilter, radius: f32, origin: Vec3, dir: Vec3, sink: &mut Sink) -> Option<f32> {
        if !filter.sees_terrain() {
            return None;
        }
        let hit = self.terrain.as_ref()?.heightfield().cast(radius, origin, dir, sink.reach);
        sink.visit(ColliderRef::Terrain, hit.map_or(f32::NAN, |h| h.t));
        let hit = hit?;
        sink.record(hit, ColliderRef::Terrain, layer::TERRAIN, 0);
        (sink.collect == Collect::Nearest).then_some(sink.reach)
    }

    fn cast_static(&self, i: u32, filter: &QueryFilter, radius: f32, origin: Vec3, dir: Vec3, sink: &mut Sink) -> Option<f32> {
        let c = &self.statics[i as usize];
        if !filter.accepts(c.layer, c.owner) || !self.static_live(i) {
            return None;
        }
        let hit = narrow(c, radius, origin, dir, sink.reach, sink.backfaces);
        sink.visit(ColliderRef::Static(i), hit.map_or(f32::NAN, |h| h.t));
        let hit = hit?;
        sink.record(hit, ColliderRef::Static(i), c.layer, c.owner);
        (sink.collect == Collect::Nearest).then_some(sink.reach)
    }

    /// `spherecast` (`radius` 0: `raycast`) plus each terrain/static hit in visit order: the
    /// collider, the reach it was handed, its distance. For tracing order questions.
    pub fn spherecast_traced(&self, origin: Vec3, direction: Vec3, radius: f32, max: f32, filter: &QueryFilter) -> (Option<Hit>, Vec<Visit>) {
        let mut out = Vec::with_capacity(1);
        let trace = self.cast(origin, direction, radius, max, filter, Collect::Nearest, &mut out, true, false);
        (out.pop(), trace.unwrap_or_default())
    }
}

/// A traced narrow-phase hit: collider, the reach it was handed, its distance.
pub type Visit = (ColliderRef, f32, f32);
