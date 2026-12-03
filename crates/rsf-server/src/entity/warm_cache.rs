//! Entities vanilla held a valid `_NetworkCache` for when the capture began (tools/replay
//! `warm_caches.rs`: their first `Entities` send went unordered, which FilterPairsForThreads gives
//! only a fully cached chain). A connection before the capture serialized them and nothing
//! invalidated them before that send; ours boots with no caches, so its first send would serialize,
//! ordered. Each counts as cached ([`net_cache::cached_for`](super::net_cache::cached_for)) until
//! its first send fills the real cache.

use std::collections::HashSet;

use bevy_ecs::prelude::*;
use serde::Deserialize;

/// `rsf.pins` `warm_caches`.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct WarmPins {
    #[serde(default)]
    pub warm_caches: HashSet<u64>,
}

/// Whether `e` still carries vanilla's pre-capture cache.
pub fn pending(world: &World, e: Entity) -> bool {
    let Some(id) = world.get::<super::Networkable>(e).map(|n| n.id.0) else { return false };
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.warm.warm_caches.contains(&id))
}

/// `e`'s first send: from here its own cache (or its absence) decides.
pub fn consume(world: &mut World, e: Entity) {
    let Some(id) = world.get::<super::Networkable>(e).map(|n| n.id.0) else { return };
    if let Some(mut p) = world.get_resource_mut::<crate::gather::pins::SpawnPins>() {
        p.warm.warm_caches.remove(&id);
    }
}
