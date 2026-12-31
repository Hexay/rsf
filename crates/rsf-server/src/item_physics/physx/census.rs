//! The few entities a fixed step's lists (`rides::wanted`, `bodies::adopt_saved`) can hold, kept from spawn to kill, so
//! that no step asks every entity. Unordered: a list whose order reaches the scene takes its query's
//! ([`in_query_order`]).

use bevy_ecs::change_detection::Tick;
use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::prelude::*;
use bevy_ecs::query::{QueryData, QueryFilter};

use super::Scene;
use crate::entity::Networkable;
use crate::entity::net_cached::{generation, with_query};

/// Gotcha: the classes `kinds::kind` takes for their prefab alone; one missing here is never adopted from a save.
const DROPPABLE: [&str; 5] = ["DroppedItemContainer", "FireBall", "LockedByEntCrate", "HackableLockedCrate", "BaseCorpse"];

#[derive(Default)]
pub(super) struct Census {
    generation: Option<u64>,
    seen: Tick,
    rides: EntityHashSet,
    droppable: EntityHashSet,
}

/// Brought up to date when a networkable came or went since the last call.
fn refreshed<R>(world: &mut World, f: impl FnOnce(&Census) -> R) -> Option<R> {
    let mut census = std::mem::take(&mut world.get_non_send_mut::<Scene>()?.census);
    let now = Some(generation(world));
    if census.generation != now {
        census.generation = now;
        let since = std::mem::replace(&mut census.seen, world.increment_change_tick());
        let new = world.last_change_tick_scope(since, |world| {
            with_query::<(Entity, &Networkable), Changed<Networkable>, _>(world, |q, w| q.iter(w).map(|(e, n)| (e, n.prefab_id)).collect::<Vec<_>>())
        });
        let alive = |e: &Entity| world.get::<Networkable>(*e).is_some();
        census.rides.retain(alive);
        census.droppable.retain(alive);
        let prefabs = world.resource::<crate::truth::Prefabs>();
        for (e, prefab) in new {
            let Some(info) = prefabs.get(prefab) else { continue };
            if info.is("PlayerHelicopter") {
                census.rides.insert(e);
            }
            if DROPPABLE.iter().any(|t| info.is(t)) {
                census.droppable.insert(e);
            }
        }
    }
    let out = f(&census);
    world.get_non_send_mut::<Scene>()?.census = census;
    Some(out)
}

/// Every `PlayerHelicopter`, or without a scene every networkable.
pub(super) fn rides(world: &mut World) -> Vec<Entity> {
    match refreshed(world, |c| c.rides.iter().copied().collect()) {
        Some(rides) => rides,
        None => with_query::<Entity, With<Networkable>, _>(world, |q, w| q.iter(w).collect()),
    }
}

/// Every entity `kinds::kind` may take for its prefab alone.
pub(super) fn droppable(world: &mut World) -> Vec<Entity> {
    refreshed(world, |c| c.droppable.iter().copied().collect()).unwrap_or_default()
}

/// `found` as a query of `D` and `F` meets them.
pub(super) fn in_query_order<D, F>(world: &mut World, found: Vec<Entity>) -> Vec<Entity>
where
    D: QueryData + 'static,
    F: QueryFilter + 'static,
{
    if found.len() < 2 {
        return found;
    }
    let found: EntityHashSet = found.into_iter().collect();
    with_query::<(Entity, D), F, _>(world, |q, w| q.iter(w).map(|x| x.0).filter(|e| found.contains(e)).collect())
}
