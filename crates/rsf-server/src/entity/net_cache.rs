//! Whether an entity's network cache (`BaseNetworkable._NetworkCache`) is valid: set by a network
//! serialization the viewer `CanUseNetworkCache`, dropped by `InvalidateNetworkCache` (every
//! `SendNetworkUpdate` / `SendNetworkUpdateImmediate`). Only the flag is modelled, not the cached
//! bytes. It decides whether a queued snapshot goes ordered (`admission`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::player::{Player, flags};
use crate::net::ConnId;

/// `_NetworkCache != null`, with the clock it serialized at: a cached send repeats its bytes
/// (BaseNetworkable.ToStreamForNetwork), `time` and `createdThisFrame` included.
#[derive(Component, Debug, Clone, Copy)]
pub struct NetCache {
    pub time: f32,
    pub frame: u64,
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
