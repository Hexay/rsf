//! Whether an entity's network cache (`BaseNetworkable._NetworkCache`) is valid: set by a network
//! serialization the viewer `CanUseNetworkCache`, dropped by `InvalidateNetworkCache` (every
//! `SendNetworkUpdate` / `SendNetworkUpdateImmediate`). Only the flag is modelled, not the cached
//! bytes. It decides whether a queued snapshot goes ordered (`admission`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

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

/// Viewers whose queued send of this entity follows a vanilla update made just before that
/// viewer's update (a puppet's pinned delivery): the cache drops right before that viewer's pairs
/// are classified, not when the pin came due (another viewer's update in between would refill it).
#[derive(Component, Debug, Default)]
pub struct StaleFor(Vec<Entity>);

/// `e`'s cache drops before `viewer`'s next classification of it.
pub fn stale_for(world: &mut World, e: Entity, viewer: Entity) {
    if let Ok(mut em) = world.get_entity_mut(e) {
        let mut s = em.take::<StaleFor>().unwrap_or_default();
        if !s.0.contains(&viewer) {
            s.0.push(viewer);
        }
        em.insert(s);
    }
}

/// `stale_for`'s invalidation, when `viewer` classifies `e` now.
pub fn invalidate_if_stale(world: &mut World, e: Entity, viewer: Entity) {
    let Some(mut s) = world.get_mut::<StaleFor>(e) else { return };
    let Some(i) = s.0.iter().position(|&v| v == viewer) else { return };
    s.0.swap_remove(i);
    if s.0.is_empty() {
        world.entity_mut(e).remove::<StaleFor>();
    }
    invalidate(world, e);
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

/// A plugin's OnEntitySaved edit of the serialization the cache holds: vanilla's cached sends
/// repeat its bytes.
#[derive(Component, Debug, Clone)]
pub struct PluginSaved(ProtoEntity);

/// OnEntitySaved where `ToStreamForNetwork` serializes (nothing cached for `viewer`); a cached send
/// takes the cached edit instead.
pub fn plugin_saved(world: &mut World, target: Entity, viewer: Entity, conn: ConnId, msg: &mut ProtoEntity) {
    if !rsf_plugins::subscribed(rsf_plugins::Hook::OnEntitySaved) {
        return;
    }
    if cached_for(world, target, viewer, conn) {
        if let Some(p) = world.get::<PluginSaved>(target) {
            *msg = p.0.clone();
        }
        return;
    }
    let edited = crate::plugins::net_hooks::entity_saved(world, target, viewer, msg);
    if let Ok(mut em) = world.get_entity_mut(target) {
        match edited && can_use(em.world(), target, viewer, conn) {
            true => em.insert(PluginSaved(msg.clone())),
            false => em.remove::<PluginSaved>(),
        };
    }
}
