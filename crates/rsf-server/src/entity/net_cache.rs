//! Whether an entity's network cache (`BaseNetworkable._NetworkCache`) is valid: set by a network
//! serialization the viewer `CanUseNetworkCache`, dropped by `InvalidateNetworkCache` (every
//! `SendNetworkUpdate` / `SendNetworkUpdateImmediate`). Only the flag is modelled, not the cached
//! bytes. It decides whether a queued snapshot goes ordered (`admission`).

use bevy_ecs::prelude::*;

use super::player::{Player, flags};
use crate::net::ConnId;

/// `_NetworkCache != null`.
#[derive(Component, Debug, Clone, Copy)]
pub struct NetCache;

/// Types whose `CanUseNetworkCache` is always false (overrides, or `ShouldNetworkOwnerInfo`).
const NEVER_CACHED: &[&str] = &[
    "ApartmentBuilding",
    "AutoTurret",
    "BuildingPrivlidge",
    "CodeLock",
    "DeepSeaManager",
    "DisplayingBoxStorage",
    "SleepingBag",
    "CarvablePumpkin",
    "Drone",
    "KeyLock",
    "PhotoFrame",
    "Signage",
    "SprayCanSpray_Freehand",
];

/// port: BaseNetworkable.CanUseNetworkCache — `server.netcache` (true), with BasePlayer's (an
/// admin viewer or the player's own connection: no) and BaseProjectile's (not to its owner)
/// overrides; `ApartmentRoom`/`RentableShop`'s per-user rules are not ported (treated as cached).
#[crate::probe::hit]
pub fn can_use(world: &World, target: Entity, viewer: Entity, conn: ConnId) -> bool {
    let chain = world
        .get::<super::Networkable>(target)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .map(|i| i.chain.as_slice())
        .unwrap_or_default();
    let is = |t: &str| chain.iter().any(|c| c == t);
    if NEVER_CACHED.iter().any(|t| is(t)) {
        return false;
    }
    if let Some(p) = world.get::<Player>(target) {
        let admin = world.get::<Player>(viewer).is_some_and(|v| v.has(flags::IS_ADMIN));
        return !admin && p.owner != Some(conn);
    }
    if is("BaseProjectile") {
        let owner = super::held::owner_player(world, target).and_then(|o| world.get::<Player>(o)?.owner);
        return owner != Some(conn);
    }
    true
}

/// port: BaseNetworkable.InvalidateNetworkCache
#[crate::probe::hit]
pub fn invalidate(world: &mut World, e: Entity) {
    if let Ok(mut em) = world.get_entity_mut(e) {
        em.remove::<NetCache>();
    }
}

/// `HasNetworkCache && CanUseNetworkCache(conn)`: a snapshot that needs no serialization.
pub fn cached_for(world: &World, target: Entity, viewer: Entity, conn: ConnId) -> bool {
    world.get::<NetCache>(target).is_some() && can_use(world, target, viewer, conn)
}
