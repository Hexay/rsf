//! `PhysicsWorld`: terrain + static prefab colliders (BVH) + dynamic entity colliders (grid).
//! `Send + Sync`; queries take `&self` and run in parallel, dynamic edits take a short write lock.

mod box_cast;
mod build;
mod capsule_cast;
mod dynamic;
mod map_entities;
mod filter;
mod ignores;
mod margin;
mod overlap;
mod owners;
mod prevent;
mod pruner;
mod query;
mod triggers;

pub use build::{MapBuild, MapPlacement, map_placements};
pub use dynamic::DynamicHandle;
pub use filter::QueryFilter;
pub use owners::OwnersCache;
pub use pruner::{EntityStats, StaticTree, TreeStats};
pub use query::Visit;

use std::sync::{PoisonError, RwLock, RwLockReadGuard};

use crate::bvh::{Bvh, LayerMasks};
use crate::layers::{self, Layer};
use crate::math::px_bounds::PxShape;
use crate::math::{Aabb, Vec3};
use crate::shape::{Collider, Geom, Owner};
use crate::terrain::Terrain;
use dynamic::DynamicSet;

/// Which collider a hit or overlap found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColliderRef {
    Terrain,
    Static(u32),
    Dynamic(DynamicHandle),
    /// `WaterSystem.Trace`'s hit: no collider (`water::Ocean`).
    Water,
    /// A trigger collider (`QueryFilter::hit_triggers`).
    Trigger(TriggerRef),
}

/// A trigger collider: a map placement's, or an entity's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TriggerRef {
    Static(u32),
    Dynamic(DynamicHandle),
}

/// `RaycastHit` as the server reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub collider: ColliderRef,
    pub layer: Layer,
    pub owner: Owner,
    /// `RaycastHit.triangleIndex` for mesh colliders and the terrain.
    pub triangle: Option<u32>,
}

pub struct PhysicsWorld {
    terrain: Option<Terrain>,
    statics: Vec<Collider>,
    /// Whether any static has an owner (`overlap_owners` skips the statics when none has).
    owned_statics: bool,
    /// The layers any static is on: a query masking all of them out skips the static BVH.
    static_layers: i32,
    static_bvh: Bvh,
    static_masks: LayerMasks,
    /// `static_masks` of the statics outside `static_tree` alone.
    outside_masks: LayerMasks,
    /// Vanilla's static pruner tree as dumped; queries walk the `DynamicSet`'s copy, which holds our entity colliders.
    static_tree: Option<StaticTree>,
    /// `Collider.excludeLayers` of the statics that have any, by index.
    static_excludes: std::collections::HashMap<u32, i32>,
    ignores: ignores::TerrainIgnores,
    water_ignores: ignores::TerrainIgnores,
    prevent: prevent::PreventVolumes,
    triggers: triggers::Triggers,
    map_entities: map_entities::MapEntities,
    dynamic: RwLock<DynamicSet>,
    ocean: Option<crate::water::Ocean>,
    /// The static indices of the `TerrainMargin` planes (`margin::terrain_margins`).
    margins: std::ops::Range<u32>,
    /// The static indices of the generated road meshes (`is_road_mesh`).
    roads: Vec<u32>,
    /// Per map static its `library::Surfaces` name index; a static past the end has none.
    surfaces: Vec<u32>,
    /// Each map placement's prefab id with its first static index, ascending; the generated statics' id is 0.
    placed: Vec<(u32, u32)>,
    /// `GamePhysics::outer_bounds` for every `GamePhysics::new` on this world.
    pub outer_bounds: Option<Aabb>,
    queries: std::sync::atomic::AtomicU64,
    /// Unique per world in the process (`OwnersCache` keys).
    id: u64,
}

/// Sizes of the world's parts, for the load report.
#[derive(Clone, Copy, Debug, Default)]
pub struct WorldStats {
    pub statics: usize,
    pub static_meshes: usize,
    pub dynamics: usize,
    pub bytes: usize,
}

impl PhysicsWorld {
    pub fn new(terrain: Option<Terrain>, statics: Vec<Collider>) -> PhysicsWorld {
        let boxes: Vec<Aabb> = statics.iter().map(|c| c.geom.aabb()).collect();
        let static_bvh = Bvh::build(&boxes, 0.0);
        PhysicsWorld {
            terrain,
            owned_statics: statics.iter().any(|c| c.owner != 0),
            static_layers: statics.iter().fold(0, |m, c| m | layers::bit(c.layer)),
            static_masks: LayerMasks::new(&static_bvh, |i| layers::bit(statics[i as usize].layer)),
            outside_masks: LayerMasks::default(),
            statics,
            static_bvh,
            static_tree: None,
            static_excludes: Default::default(),
            ignores: ignores::TerrainIgnores::new(Vec::new()),
            water_ignores: ignores::TerrainIgnores::new(Vec::new()),
            prevent: Default::default(),
            triggers: Default::default(),
            map_entities: Default::default(),
            dynamic: RwLock::default(),
            ocean: None,
            margins: 0..0,
            roads: Vec::new(),
            surfaces: Vec::new(),
            placed: Vec::new(),
            outer_bounds: None,
            queries: Default::default(),
            id: dynamic::next_stamp(),
        }
    }

    /// Loads a `PxPruner` dump of this world's static pruner (tools/truth); without one, casts
    /// visit the terrain first.
    pub fn set_static_tree(&mut self, dump: &str) -> Result<TreeStats, String> {
        let (tree, stats) = StaticTree::parse(dump, &self.statics)?;
        let outside = |i: u32| if tree.outside[i as usize] { layers::bit(self.statics[i as usize].layer) } else { 0 };
        self.outside_masks = LayerMasks::new(&self.static_bvh, outside);
        self.static_tree = Some(tree);
        self.write_dynamic(|set| set.set_static_tree(self.static_tree.clone()));
        Ok(stats)
    }

    pub fn clear_static_tree(&mut self) {
        self.static_tree = None;
        self.write_dynamic(|set| set.set_static_tree(None));
    }

    pub fn set_ocean(&mut self, ocean: Option<crate::water::Ocean>) {
        self.ocean = ocean;
    }

    /// port: WaterSystem.Trace(Ray,Vector3,float) — the calm sea's hit point (`water::Ocean::trace`); `None` without
    /// a terrain or the map's topology.
    pub fn water_trace(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<Vec3> {
        self.ocean.as_ref()?.trace(self.terrain.as_ref()?, origin, direction, max_distance)
    }

    /// Sets the terrain-ignore volumes (`TerrainCollisionTrigger`s).
    pub fn set_terrain_ignores(&mut self, volumes: Vec<Collider>) {
        self.ignores = ignores::TerrainIgnores::new(volumes);
    }

    pub fn terrain_ignore_count(&self) -> usize {
        self.ignores.len()
    }

    /// port: TerrainCollision.GetIgnore(Vector3,float) — at `pos`, `radius`: inside a terrain-ignore volume, where the
    /// terrain collider does not collide.
    pub fn terrain_ignored(&self, pos: Vec3, radius: f32) -> bool {
        self.ignores.touches(pos, radius)
    }

    /// A static collider's `Collider.excludeLayers` (0 when none).
    pub fn static_excludes(&self, index: u32) -> i32 {
        self.static_excludes.get(&index).copied().unwrap_or(0)
    }

    pub fn set_static_excludes(&mut self, index: u32, layers: i32) {
        if layers == 0 {
            self.static_excludes.remove(&index);
        } else {
            self.static_excludes.insert(index, layers);
        }
    }

    pub fn terrain(&self) -> Option<&Terrain> {
        self.terrain.as_ref()
    }

    /// `TerrainMeta.HeightMap.GetHeight`, or 0 without a terrain.
    pub fn terrain_height(&self, x: f32, z: f32) -> f32 {
        self.terrain.as_ref().map_or(0.0, |t| t.height(x, z))
    }

    pub fn terrain_normal(&self, x: f32, z: f32) -> Vec3 {
        self.terrain.as_ref().map_or(Vec3::UP, |t| t.normal(x, z))
    }

    pub fn set_terrain_margins(&mut self, statics: std::ops::Range<u32>) {
        self.margins = statics;
    }

    /// Whether the collider is one of the `TerrainMargin` planes (GameObject name "TerrainMargin").
    pub fn is_terrain_margin(&self, collider: ColliderRef) -> bool {
        matches!(collider, ColliderRef::Static(i) if self.margins.contains(&i))
    }

    pub fn static_collider(&self, index: u32) -> Option<&Collider> {
        self.statics.get(index as usize)
    }

    pub fn statics(&self) -> &[Collider] {
        &self.statics
    }

    /// An entity collider's world AABB, if it still exists (names the part behind a log line).
    pub fn dynamic_bounds(&self, collider: ColliderRef) -> Option<Aabb> {
        match collider {
            ColliderRef::Dynamic(h) => self.read_dynamic().get(h).map(|c| c.geom.aabb()),
            _ => None,
        }
    }

    /// The layer and owner behind a reference, if it still exists.
    pub fn describe(&self, collider: ColliderRef) -> Option<(Layer, Owner)> {
        match collider {
            ColliderRef::Terrain => self.terrain.as_ref().map(|_| (layers::layer::TERRAIN, 0)),
            ColliderRef::Static(i) => self.statics.get(i as usize).map(|c| (c.layer, c.owner)),
            ColliderRef::Dynamic(h) => self.read_dynamic().get(h).map(|c| (c.layer, c.owner)),
            ColliderRef::Water => Some((layers::layer::WATER, 0)),
            ColliderRef::Trigger(t) => self.trigger(t).map(|c| (c.layer, c.owner)),
        }
    }

    pub fn add_dynamic(&self, collider: Collider) -> DynamicHandle {
        self.write_dynamic(|set| set.insert(collider, false))
    }

    /// [`Self::add_dynamic`] for a collider on a Rigidbody: it sits in the dynamic pruner, after
    /// every static in a query's order and moved by `set_dynamic_geom` as PhysX's `markForUpdate`.
    pub fn add_dynamic_body(&self, collider: Collider) -> DynamicHandle {
        self.write_dynamic(|set| set.insert(collider, true))
    }

    /// Whether a dynamic collider sits in the dynamic pruner (`add_dynamic_body`).
    pub fn on_body(&self, handle: DynamicHandle) -> bool {
        self.read_dynamic().on_body(handle)
    }

    /// PhysX:SceneQueryManager.afterSync's dynamic-pruner part: once per simulation step.
    pub fn dynamic_after_sync(&self) {
        self.write_dynamic(DynamicSet::after_sync);
    }

    /// Moves (or reshapes) a dynamic collider; `px` replaces its `Collider::px`. `false` if the handle is stale.
    pub fn set_dynamic_geom(&self, handle: DynamicHandle, geom: Geom, px: Option<PxShape>) -> bool {
        self.write_dynamic(|set| set.set_geom(handle, geom, px))
    }

    /// Which entity a dynamic collider names; it stays where it is in a query's order.
    pub fn set_dynamic_owner(&self, handle: DynamicHandle, owner: crate::shape::Owner) -> bool {
        self.write_dynamic(|set| set.set_owner(handle, owner))
    }

    pub fn remove_dynamic(&self, handle: DynamicHandle) -> Option<Collider> {
        self.write_dynamic(|set| set.remove(handle))
    }

    /// Drops every dynamic collider. Sims share a loaded world through an `Arc`, so one sim
    /// after another in a process (tools/fuzz) must start from none.
    pub fn clear_dynamics(&self) {
        self.write_dynamic(|set| {
            *set = DynamicSet::default();
            set.set_static_tree(self.static_tree.clone());
        });
    }

    /// How entity colliders joined the static pruner tree so far (`None`: no tree).
    pub fn static_tree_entities(&self) -> Option<EntityStats> {
        self.read_dynamic().static_tree().map(|t| t.entities)
    }

    pub fn dynamic_count(&self) -> usize {
        self.read_dynamic().len()
    }

    pub fn dynamic(&self, handle: DynamicHandle) -> Option<Collider> {
        self.read_dynamic().get(handle).cloned()
    }

    pub fn stats(&self) -> WorldStats {
        let mut meshes = std::collections::HashSet::new();
        let mut bytes =
            self.statics.capacity() * size_of::<Collider>() + self.static_bvh.memory_bytes();
        for c in &self.statics {
            if let Geom::Mesh { mesh, .. } = &c.geom
                && meshes.insert(std::sync::Arc::as_ptr(mesh))
            {
                bytes += mesh.memory_bytes();
            }
        }
        let dynamic = self.read_dynamic();
        bytes += dynamic.memory_bytes() + self.terrain.as_ref().map_or(0, Terrain::memory_bytes);
        WorldStats {
            statics: self.statics.len(),
            static_meshes: meshes.len(),
            dynamics: dynamic.len(),
            bytes,
        }
    }

    // A poisoned lock means a panic mid-edit; the grid is still structurally valid, so keep serving.
    fn read_dynamic(&self) -> RwLockReadGuard<'_, DynamicSet> {
        self.dynamic.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_dynamic<R>(&self, f: impl FnOnce(&mut DynamicSet) -> R) -> R {
        f(&mut self.dynamic.write().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests;
