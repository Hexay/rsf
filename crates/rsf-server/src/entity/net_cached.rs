//! Per-frame scans kept across frames, without changing what they see:
//! - `net_cached`: a value derived from the set of networkables and their prefabs alone, rebuilt
//!   once a `Networkable` was added, replaced or removed since (`key_cached`: by its key alone);
//! - `with_query`: a `QueryState` (a fresh `world.query` scans the archetypes), rebuilt once an
//!   archetype was added since: a state kept across new archetypes would list them in another
//!   order than a fresh one (`update_archetypes` walks a hash map), and callers iterate;
//! - `take_slot`/`put_slot`: mutable per-type state (a persistent work queue's list).
//!
//! Gotcha: the caches live in `NetIndex`, not in a resource of their own. A resource is an
//! entity with its own archetype: one created mid-run shifts the ids of later entities and
//! archetypes, so the hash order of other queries, and replays stop being byte-identical.

use std::any::{Any, TypeId};
use std::fmt;
use std::sync::Arc;

use bevy_ecs::archetype::ArchetypeGeneration;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::*;
use bevy_ecs::query::{QueryData, QueryFilter};
use bevy_ecs::world::DeferredWorld;
use rustc_hash::{FxHashMap, FxHashSet};

use super::{NetIndex, Networkable};
use crate::truth::{PrefabInfo, Prefabs};

type Boxed = Box<dyn Any + Send + Sync>;

#[derive(Default)]
pub struct Caches {
    /// `Networkable` inserts, replacements and removals.
    generation: u64,
    by_prefab: FxHashMap<u32, FxHashSet<Entity>>,
    values: FxHashMap<TypeId, Boxed>,
    queries: FxHashMap<TypeId, Boxed>,
    /// [`take_slot`]'s per-type state.
    slots: FxHashMap<TypeId, Boxed>,
    /// Entities inside `kill::destroy` (`kill::kill_mode`'s IsDestroyed guard); here, not a resource (gotcha above).
    pub(super) dying: Vec<Entity>,
    pub(crate) kids: crate::children::kids::Kids,
    /// The entities with `LimitNetworking`, for readers without a query.
    pub(crate) limited: FxHashSet<Entity>,
    /// `LegacyShelter.sheltersPerPlayer`; here for the same reason.
    pub(crate) shelters: crate::deployable::small::legacy_shelter_port::SheltersPerPlayer,
    /// `BoatBuildingStation.bbsPerPlayer`, oldest first; here for the same reason.
    pub(crate) boat_stations: FxHashMap<u64, Vec<Entity>>,
    /// `Planner.serverStartDurationPlacementPosition` and `…Time` by planner; here for the same reason.
    pub(crate) duration_places: FxHashMap<Entity, (rsf_physics::Vec3, f32)>,
    /// `MonumentBlocker`s' decay clocks.
    pub(crate) blockers: FxHashMap<Entity, crate::monument_blocker::DecayClock>,
    /// Deployed metal detectors' state (`weapons::metal_detector`).
    pub(crate) detectors: FxHashMap<Entity, crate::weapons::metal_detector::Detector>,
    pub(crate) fishing: crate::weapons::fishing::Fishing,
    pub(crate) vines: crate::vehicle::vine::trees::Vines,
    pub(crate) ziplines: crate::vehicle::zipline::ride::Rides,
    pub(crate) boomerangs: crate::weapons::boomerang::Boomerangs,
    /// `Handcuffs.unlockStartTime` while a minigame runs (`weapons::handcuffs`).
    pub(crate) unlock_started: FxHashMap<Entity, f32>,
    /// `BasePlayer.restraintItemId`: the locked cuffs' uid by player; not saved, as in vanilla.
    pub(crate) restraint_items: FxHashMap<Entity, u64>,
    /// `MapEntity.fogImages` and `paintImages` of the maps drawn on since the start (`weapons::map_images`).
    pub(crate) map_images: FxHashMap<Entity, Box<rsf_proto::generated::protobuf::MapEntity>>,
    /// `BaseEntity.Query.Server`; here for the same reason, locked so that a reader can seat the newly spawned.
    pub(super) tree: std::sync::Mutex<super::entity_tree_port::EntityTree>,
}

impl fmt::Debug for Caches {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Caches").field("generation", &self.generation).finish_non_exhaustive()
    }
}

fn changed(world: &mut DeferredWorld, e: Entity, change: impl FnOnce(&mut FxHashSet<Entity>, Entity)) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    if let Some(mut index) = world.get_resource_mut::<NetIndex>() {
        index.1.generation += 1;
        change(index.1.by_prefab.entry(prefab).or_default(), e);
    }
}

/// `Networkable`'s insert hook.
pub(super) fn inserted(mut world: DeferredWorld, ctx: HookContext) {
    changed(&mut world, ctx.entity, |of, e| _ = of.insert(e));
}

/// `Networkable`'s discard hook: replaced, removed or despawned.
pub(super) fn discarded(mut world: DeferredWorld, ctx: HookContext) {
    changed(&mut world, ctx.entity, |of, e| _ = of.remove(&e));
}

/// The networkables whose prefab `is`, by net id: asked once per prefab, not per entity.
/// Gotcha: nothing may change a `prefab_id` in place.
pub fn of_prefab_ids(world: &World, mut is: impl FnMut(u32) -> bool) -> Vec<(u64, Entity)> {
    let Some(index) = world.get_resource::<NetIndex>() else { return Vec::new() };
    let of = index.1.by_prefab.iter().filter(|(id, _)| is(**id)).flat_map(|(_, of)| of);
    let mut all: Vec<(u64, Entity)> = of.filter_map(|&e| Some((world.get::<Networkable>(e)?.id.0, e))).collect();
    all.sort_unstable();
    all
}

/// The networkables of one prefab, in no order.
pub fn of_prefab(world: &World, prefab: u32) -> impl Iterator<Item = Entity> + '_ {
    world.get_resource::<NetIndex>().and_then(|i| i.1.by_prefab.get(&prefab)).into_iter().flatten().copied()
}

/// [`of_prefab_ids`] by the prefab's truth.
pub fn of_prefabs(world: &World, mut is: impl FnMut(&PrefabInfo) -> bool) -> Vec<(u64, Entity)> {
    let Some(prefabs) = world.get_resource::<Prefabs>() else { return Vec::new() };
    of_prefab_ids(world, |id| prefabs.get(id).is_some_and(&mut is))
}

/// Another number than before whenever a networkable came or went.
#[cfg(feature = "physx")]
pub fn generation(world: &World) -> u64 {
    world.get_resource::<NetIndex>().map_or(0, |i| i.1.generation)
}

struct Value<K, T> {
    generation: u64,
    key: K,
    value: Arc<T>,
}

/// `build`'s value, reused while no networkable came, went or changed and `key` is equal.
/// Gotcha: the slot is the (`K`, `T`) type pair; two callers sharing it evict each other's value.
pub fn net_cached<K, T>(world: &mut World, key: K, build: impl FnOnce(&mut World) -> T) -> Arc<T>
where
    K: PartialEq + Send + Sync + 'static,
    T: Send + Sync + 'static,
{
    cached(world, key, true, build)
}

/// `build`'s value, reused while `key` is equal whatever the networkables do: data fixed by the
/// world, such as the map's monuments. Same slot gotcha as [`net_cached`].
pub fn key_cached<K, T>(world: &mut World, key: K, build: impl FnOnce(&mut World) -> T) -> Arc<T>
where
    K: PartialEq + Send + Sync + 'static,
    T: Send + Sync + 'static,
{
    cached(world, key, false, build)
}

fn cached<K, T>(world: &mut World, key: K, by_generation: bool, build: impl FnOnce(&mut World) -> T) -> Arc<T>
where
    K: PartialEq + Send + Sync + 'static,
    T: Send + Sync + 'static,
{
    let id = TypeId::of::<Value<K, T>>();
    let Some(caches) = world.get_resource::<NetIndex>().map(|i| &i.1) else {
        return Arc::new(build(world));
    };
    let generation = caches.generation;
    let hit = caches.values.get(&id).and_then(|b| b.downcast_ref::<Value<K, T>>());
    if let Some(v) = hit.filter(|v| (!by_generation || v.generation == generation) && v.key == key) {
        return v.value.clone();
    }
    let value = Arc::new(build(world));
    let entry = Value { generation, key, value: value.clone() };
    world.resource_mut::<NetIndex>().1.values.insert(id, Box::new(entry));
    value
}

/// `f` over the `QueryState<D, F>` that `world.query_filtered` would give now.
pub fn with_query<D, F, R>(world: &mut World, f: impl FnOnce(&mut QueryState<D, F>, &mut World) -> R) -> R
where
    D: QueryData + 'static,
    F: QueryFilter + 'static,
{
    let id = TypeId::of::<QueryState<D, F>>();
    let now = world.archetypes().generation();
    let kept = world.get_resource_mut::<NetIndex>().and_then(|mut i| i.1.queries.remove(&id));
    let mut state = match kept.and_then(|b| b.downcast::<(ArchetypeGeneration, QueryState<D, F>)>().ok()) {
        Some(s) if s.0 == now => s,
        _ => Box::new((now, world.query_filtered::<D, F>())),
    };
    let out = f(&mut state.1, world);
    if let Some(mut index) = world.get_resource_mut::<NetIndex>() {
        index.1.queries.insert(id, state);
    }
    out
}

/// Mutable state of one type kept across frames where a resource would shift ids (gotcha above):
/// taken out while its owner runs with the world, then [`put_slot`] back. Default when absent.
pub fn take_slot<T: Default + Send + Sync + 'static>(world: &mut World) -> T {
    let kept = world.get_resource_mut::<NetIndex>().and_then(|mut i| i.1.slots.remove(&TypeId::of::<T>()));
    kept.and_then(|b| b.downcast::<T>().ok()).map_or_else(T::default, |b| *b)
}

/// [`take_slot`]'s state back (dropped without a `NetIndex`).
pub fn put_slot<T: Send + Sync + 'static>(world: &mut World, value: T) {
    if let Some(mut index) = world.get_resource_mut::<NetIndex>() {
        index.1.slots.insert(TypeId::of::<T>(), Box::new(value));
    }
}
