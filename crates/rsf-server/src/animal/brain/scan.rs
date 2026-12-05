//! The brain pass's per-frame scans over animals, kept off a query of every networkable: the
//! animals are cached while no networkable came, went or changed (`net_cached`).

use std::sync::Arc;

use bevy_ecs::prelude::*;

use super::{Ai, Brain, class_of, live_class, prefab_of};
use crate::entity::Networkable;
use crate::entity::net_cached::net_cached;
use crate::truth::Prefabs;

#[derive(PartialEq)]
struct AnimalsKey;

/// Every networked animal, in no particular order.
pub(super) fn animals(world: &mut World) -> Arc<Vec<Entity>> {
    net_cached(world, AnimalsKey, |w| {
        let mut q = w.query::<(Entity, &Networkable)>();
        let prefabs = w.resource::<Prefabs>();
        q.iter(w).filter(|(_, n)| prefabs.is_animal(n.prefab_id)).map(|(e, _)| e).collect()
    })
}

/// Whether `attach` would change anything this frame: an animal without a brain it would release
/// from its pins or give a brain. Order-free, so the attach scan itself keeps the query's order.
pub(super) fn attachable(world: &World, ai: &Ai, animals: &[Entity]) -> bool {
    let live = world.resource::<crate::config::ServerConfig>().ai.live;
    animals.iter().any(|&e| {
        let Some(uid) = world.get::<Networkable>(e).filter(|_| world.get::<Brain>(e).is_none()).map(|n| n.id.0) else { return false };
        (live && crate::animal::puppet::holds(world, uid) && class_of(world, ai, e).is_some_and(|p| live_class(world, &p)))
            || prefab_of(world, ai, e).is_some()
            || super::livestock::fresh_attachable(world, e)
    })
}
