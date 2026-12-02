//! An entity's network cache (`BaseNetworkable._NetworkCache`): the serialization a viewer that
//! `CanUseNetworkCache` got, resent as is to every such viewer until `InvalidateNetworkCache`
//! (every `SendNetworkUpdate` / `SendNetworkUpdateImmediate`, `TransformChanged`, …). A field set
//! with no update (OnDeployed's ItemOwnership) stays out of the sends until then. Whether it is
//! valid also decides whether a queued snapshot goes ordered (`admission`).

use std::sync::Arc;

use bevy_ecs::prelude::*;

use super::player::{Player, flags};
use crate::net::ConnId;

/// `_NetworkCache`: the serialized `Save`, `time`, `createdThisFrame` and an OnEntitySaved edit
/// included (BaseNetworkable.ToStreamForNetwork), and the change tick it was filled after
/// (`net_cache_items`).
#[derive(Component, Debug, Clone)]
pub struct NetCache(pub Arc<[u8]>, pub bevy_ecs::change_detection::Tick);

/// The cache of `e`, unless a container dirty mark since dropped it (`net_cache_items`).
pub fn live(world: &World, e: Entity) -> Option<&NetCache> {
    world.get::<NetCache>(e).filter(|c| !super::net_cache_items::items_changed(world, e, c.1))
}

/// Fills `e`'s cache with `bytes`; later container dirty marks drop it.
pub fn fill(world: &mut World, e: Entity, bytes: Arc<[u8]>) {
    let since = world.increment_change_tick();
    world.entity_mut(e).insert(NetCache(bytes, since));
}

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
    // NPC players (ScarecrowNPC, HumanNPC) carry no `Player` but take BasePlayer's override too.
    if world.get::<Player>(target).is_some() || is("BasePlayer") {
        let admin = world.get::<Player>(viewer).is_some_and(|v| v.has(flags::IS_ADMIN));
        return !admin && world.get::<Player>(target).and_then(|p| p.owner) != Some(conn);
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
    if let Some(n) = world.get::<super::Networkable>(e) {
        crate::animal::brain::livestock_save_cache::cleared(world.id(), n.id.0);
    }
    if let Ok(mut em) = world.get_entity_mut(e) {
        em.remove::<NetCache>();
    }
    super::rust_log::log_entry(world, e, super::rust_log::EntryType::Network, 3, &|| "InvalidateNetworkCache".into());
}

/// port: ConVar.Server.save — `InvalidateNetworkCache` on every `BaseEntity.saveList` entity.
#[crate::probe::hit]
pub fn invalidate_saved(world: &mut World) {
    let live: Vec<Entity> = world
        .get_resource::<crate::persist::save_list::SaveList>()
        .map(|l| l.iter().filter_map(|s| match s { crate::persist::save_list::Slot::Live(e) => Some(*e), _ => None }).collect())
        .unwrap_or_default();
    for e in live {
        invalidate(world, e);
    }
}

/// `HasNetworkCache && CanUseNetworkCache(conn)`: a snapshot that needs no serialization.
pub fn cached_for(world: &World, target: Entity, viewer: Entity, conn: ConnId) -> bool {
    live(world, target).is_some() && can_use(world, target, viewer, conn)
}
