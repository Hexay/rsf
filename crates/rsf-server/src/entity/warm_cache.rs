//! Entities vanilla held a valid `_NetworkCache` for when the capture began (tools/replay
//! `warm_caches.rs`: their first `Entities` send went unordered, which FilterPairsForThreads gives
//! only a fully cached chain). A connection before the capture serialized them and nothing
//! invalidated them before that send; ours boots with no caches, so its first send would serialize,
//! ordered. Each counts as cached ([`net_cache::cached_for`](super::net_cache::cached_for)) until
//! its first send.
//!
//! The pin also carries that cache's bytes (pre-window state, like window.sav). [`install`] fills
//! ours' cache with them once the entity exists; from there it is an ordinary cache, reused until
//! ours' own invalidations (a move, an update) drop it, as vanilla's.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use base64::Engine;
use bevy_ecs::prelude::*;
use serde::{Deserialize, Deserializer};

/// `rsf.pins` `warm_caches`: net id → the cache's `Entities.entity` bytes (base64).
#[derive(Debug, Default, Clone, Deserialize)]
pub struct WarmPins {
    #[serde(default, deserialize_with = "payloads")]
    pub warm_caches: HashMap<u64, Arc<[u8]>>,
    #[serde(skip)]
    installed: HashSet<u64>,
}

fn payloads<'de, D: Deserializer<'de>>(d: D) -> Result<HashMap<u64, Arc<[u8]>>, D::Error> {
    // Gotcha: under Full's #[serde(flatten)] JSON keys stay strings, so no HashMap<u64, _> here.
    let raw = HashMap::<String, String>::deserialize(d)?;
    raw.into_iter()
        .map(|(id, b64)| {
            let id = id.parse::<u64>().map_err(serde::de::Error::custom)?;
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(serde::de::Error::custom)?;
            Ok((id, bytes.into()))
        })
        .collect()
}

fn pins(world: &World) -> Option<&WarmPins> {
    world.get_resource::<crate::gather::pins::SpawnPins>().map(|p| &p.warm)
}

/// Whether `e` still carries vanilla's pre-capture cache.
pub fn pending(world: &World, e: Entity) -> bool {
    let Some(id) = world.get::<super::Networkable>(e).map(|n| n.id.0) else { return false };
    pins(world).is_some_and(|p| p.warm_caches.contains_key(&id))
}

/// `e`'s first send: from here its own cache (or its absence) decides.
pub fn consume(world: &mut World, e: Entity) {
    let Some(id) = world.get::<super::Networkable>(e).map(|n| n.id.0) else { return };
    if let Some(mut p) = world.get_resource_mut::<crate::gather::pins::SpawnPins>() {
        p.warm.warm_caches.remove(&id);
        p.warm.installed.remove(&id);
    }
}

/// Fills the cache of each pending entity that exists by now and has none, at its current pose.
/// Runs first in the frame (schedule), so a later move or update drops it.
pub fn install(world: &mut World) {
    let Some(p) = pins(world) else { return };
    if p.installed.len() == p.warm_caches.len() {
        return;
    }
    let Some(index) = world.get_resource::<super::NetIndex>() else { return };
    let due: Vec<(u64, Entity, Arc<[u8]>)> = p
        .warm_caches
        .iter()
        .filter(|(id, _)| !p.installed.contains(id))
        .filter_map(|(&id, b)| Some((id, *index.0.get(&super::NetId(id))?, b.clone())))
        .collect();
    for (id, e, bytes) in due {
        if world.get::<super::net_cache::NetCache>(e).is_none() {
            super::net_cache::fill(world, e, bytes);
        }
        if let Some(mut s) = world.get_resource_mut::<crate::gather::pins::SpawnPins>() {
            s.warm.installed.insert(id);
        }
    }
}
