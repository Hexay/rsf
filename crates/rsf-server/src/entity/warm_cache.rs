//! Entities vanilla held a valid `_NetworkCache` for when the capture began (tools/replay
//! `warm_caches.rs`: their first `Entities` send went unordered, which FilterPairsForThreads gives
//! only a fully cached chain). A connection before the capture serialized them and nothing
//! invalidated them before that send; ours boots with no caches, so its first send would serialize,
//! ordered. Each counts as cached ([`net_cache::cached_for`](super::net_cache::cached_for)) until
//! its first send.
//!
//! The pin also carries that cache's bytes (pre-window state, like window.sav). [`install`] fills
//! ours' cache with them once the entity exists (or at its first send, if that comes first); from
//! there it is an ordinary cache, reused until ours' own invalidations (a move, an update) drop it,
//! as vanilla's.
//!
//! Ids: a pin is keyed by vanilla's id. Entities ours makes at boot under ids aside
//! (`NetIds::aside`: map markers and the like, made by vanilla long before the window) are found by
//! prefab and position instead, and the pin moves to ours' id with the bytes' uid rewritten.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use base64::Engine;
use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::{Limits, Message};
use serde::{Deserialize, Deserializer};

/// How far an aside entity may sit from the pinned bytes' position (both are vanilla's placement).
const NEAR: f32 = 0.01;

/// `rsf.pins` `warm_caches`: net id → the cache's `Entities.entity` bytes (base64).
#[derive(Debug, Default, Clone, Deserialize)]
pub struct WarmPins {
    #[serde(default, deserialize_with = "payloads")]
    pub warm_caches: HashMap<u64, Arc<[u8]>>,
    #[serde(skip)]
    installed: HashSet<u64>,
    #[serde(skip)]
    aside_matched: bool,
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

fn pins_mut(world: &mut World) -> Option<Mut<'_, WarmPins>> {
    world.get_resource_mut::<crate::gather::pins::SpawnPins>().map(|p| p.map_unchanged(|p| &mut p.warm))
}

fn net_id(world: &World, e: Entity) -> Option<u64> {
    world.get::<super::Networkable>(e).map(|n| n.id.0)
}

/// Whether `e` still carries vanilla's pre-capture cache.
pub fn pending(world: &World, e: Entity) -> bool {
    let Some(id) = net_id(world, e) else { return false };
    pins(world).is_some_and(|p| p.warm_caches.contains_key(&id))
}

/// `e`'s first send: from here its own cache (or its absence) decides.
pub fn consume(world: &mut World, e: Entity) {
    let Some(id) = net_id(world, e) else { return };
    if let Some(mut p) = pins_mut(world) {
        p.warm_caches.remove(&id);
        p.installed.remove(&id);
    }
}

/// Every frame first (schedule): fills the cache of each pending entity that exists by now, at its
/// current pose, so a later move or update drops it.
pub fn install(world: &mut World) {
    let Some(p) = pins(world) else { return };
    if !p.aside_matched {
        match_aside(world);
    }
    let Some(p) = pins(world) else { return };
    if p.installed.len() == p.warm_caches.len() {
        return;
    }
    let due: Vec<u64> = p.warm_caches.keys().filter(|id| !p.installed.contains(id)).copied().collect();
    for id in due {
        if let Some(e) = super::id_pins::pinned_entity(world, id) {
            install_one(world, e);
        }
    }
}

/// Fills `e`'s cache from its pin unless done already or ours filled one: also at `e`'s first send,
/// when it spawned after this frame's [`install`].
pub fn install_one(world: &mut World, e: Entity) {
    let Some(id) = net_id(world, e) else { return };
    if id <= super::NetIds::ASIDE && super::id_pins::pinned_entity(world, id) != Some(e) {
        return;
    }
    let Some(bytes) = pins(world).filter(|p| !p.installed.contains(&id)).and_then(|p| p.warm_caches.get(&id).cloned()) else { return };
    if world.get::<super::net_cache::NetCache>(e).is_none() {
        super::net_cache::fill(world, e, bytes);
    }
    if let Some(mut p) = pins_mut(world) {
        p.installed.insert(id);
    }
}

/// Once, at the first frame: re-keys each pin no entity of ours holds to an aside entity of the
/// same prefab at the same position.
fn match_aside(world: &mut World) {
    let aside: Vec<(u64, u32, crate::math::Vec3)> = world
        .query::<(&super::Networkable, &super::Transform)>()
        .iter(world)
        .filter(|(n, _)| n.id.0 > super::NetIds::ASIDE)
        .map(|(n, t)| (n.id.0, n.prefab_id, t.position))
        .collect();
    let Some(mut p) = pins_mut(world) else { return };
    p.aside_matched = true;
    if aside.is_empty() {
        return;
    }
    let index = world.get_resource::<super::NetIndex>().map(|ix| ix.0.keys().map(|k| k.0).collect::<HashSet<_>>()).unwrap_or_default();
    let Some(p) = pins(world) else { return };
    let unheld: Vec<(u64, Arc<[u8]>)> = p.warm_caches.iter().filter(|(id, _)| !index.contains(id)).map(|(&id, b)| (id, b.clone())).collect();
    // Only a one-to-one match moves a pin: never a pick among several candidates or pins.
    let mut found: Vec<(u64, u64, ProtoEntity)> = Vec::new();
    let (mut none, mut several) = (0, 0);
    for (vanilla, bytes) in unheld {
        let Ok(msg) = ProtoEntity::decode(&bytes, Limits::NONE) else { continue };
        let (Some(n), Some(b)) = (msg.base_networkable.as_ref(), msg.base_entity.as_ref()) else { continue };
        let at = crate::math::Vec3::from_proto(&b.pos);
        let near = |p: crate::math::Vec3| (p.x - at.x).abs().max((p.y - at.y).abs()).max((p.z - at.z).abs()) <= NEAR;
        let hits: Vec<u64> = aside.iter().filter(|&&(_, prefab, pos)| prefab == n.prefab_id && near(pos)).map(|a| a.0).collect();
        match hits[..] {
            [ours] => found.push((vanilla, ours, msg)),
            [] => none += 1,
            _ => {
                several += 1;
                tracing::warn!("warm cache {vanilla}: {} aside entities match, none installed", hits.len());
            }
        }
    }
    let claims = |ours: u64| found.iter().filter(|f| f.1 == ours).count();
    let shared: HashSet<u64> = found.iter().map(|f| f.1).filter(|&o| claims(o) > 1).collect();
    let mut sharing = 0;
    for (vanilla, ours, _) in found.iter().filter(|f| shared.contains(&f.1)) {
        sharing += 1;
        tracing::warn!("warm cache {vanilla}: aside entity {ours} matches another pin too, none installed");
    }
    let mut moved = Vec::new();
    for (vanilla, ours, mut msg) in found.into_iter().filter(|f| !shared.contains(&f.1)) {
        let Some(n) = msg.base_networkable.as_mut() else { continue };
        n.uid.0 = ours;
        let Ok(rewritten) = msg.to_bytes() else { continue };
        moved.push((vanilla, ours, Arc::<[u8]>::from(rewritten)));
    }
    tracing::info!("warm caches aside: {} matched, {none} unmatched, {several} ambiguous, {sharing} sharing a match", moved.len());
    let Some(mut p) = pins_mut(world) else { return };
    for (vanilla, ours, bytes) in moved {
        p.warm_caches.remove(&vanilla);
        p.warm_caches.insert(ours, bytes);
    }
}
