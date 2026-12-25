//! An entity's network cache (`BaseNetworkable._NetworkCache`): the serialization a viewer that
//! `CanUseNetworkCache` got, resent as is to every such viewer until `InvalidateNetworkCache`
//! (every `SendNetworkUpdate` / `SendNetworkUpdateImmediate`, `TransformChanged`, …). A field set
//! with no update (OnDeployed's ItemOwnership) stays out of the sends until then. Whether it is
//! valid also decides whether a queued snapshot goes ordered (`admission`).

use std::sync::Arc;

use bevy_ecs::prelude::*;

use super::player::{Player, flags};
use crate::math::Vec3;
use bevy_ecs::change_detection::{DetectChanges, Tick};
use crate::net::ConnId;

/// `_NetworkCache`: the serialized `Save`, `time`, `createdThisFrame` and an OnEntitySaved edit
/// included (BaseNetworkable.ToStreamForNetwork), the pose it was filled at, and the change tick
/// before the fill.
#[derive(Component, Debug, Clone)]
pub struct NetCache(pub Arc<[u8]>, pub Option<(Vec3, Vec3)>, pub Tick);

/// The cache of `e`, unless a move or an update queued since the fill dropped it.
pub fn live(world: &World, e: Entity) -> Option<&NetCache> {
    world.get::<NetCache>(e).filter(|c| !moved_or_dirty(world, e, c) && !super::contents_dirty::pending(world, e))
}

pub fn pose(world: &World, e: Entity) -> Option<(Vec3, Vec3)> {
    world.get::<super::Transform>(e).map(|t| (t.position, t.rotation))
}

/// port: BaseNetworkable.SendNetworkUpdate — `InvalidateNetworkCache` at the call: a
/// `NetworkDirty` set after the fill (ours queues the update itself to the frame's end; one set
/// before the fill was already invalidated by it).
/// port: BaseEntity.TransformChanged — a pose change, also by ours' moves that bypass
/// `transform_changed`; a rewrite of the same pose is no change. A body ours' physics moves on a
/// position tick (`item_physics::net_position`) waits for that tick, as vanilla's `hasChanged`
/// does: FixedUpdate moves it, the frame's snapshots still send the cache, the tick invalidates
/// (antihack3-vineterrain-s32 item_drop 38561: a 1e-6 settle drift, cached resends).
/// TODO(exact): a pinned track (`item_physics::track`) keeps the pose rule: its poses' frames
/// and ours' tick phase don't match vanilla's (clocks3-loot-w8 corpse 34763 ticked a frame late).
#[crate::probe::hit]
fn moved_or_dirty(world: &World, e: Entity, c: &NetCache) -> bool {
    let queued = world
        .entity(e)
        .get_ref::<super::NetworkDirty>()
        .is_some_and(|d| d.last_changed().is_newer_than(c.2, world.read_change_tick()));
    queued || moved_since(world, e, c.1)
}

/// Whether `e` left `at`, its pose at a cache's fill ([`moved_or_dirty`]'s rule).
pub fn moved_since(world: &World, e: Entity, at: Option<(Vec3, Vec3)>) -> bool {
    let ticked = world.get::<crate::item_physics::net_position::PositionTick>(e).is_some()
        && world.get::<crate::item_physics::track::Track>(e).is_none();
    !ticked && pose(world, e) != at
}

/// Fills `e`'s cache with `bytes` ([`live`]).
pub fn fill(world: &mut World, e: Entity, bytes: Arc<[u8]>) {
    super::contents_dirty::apply(world, e);
    let at = pose(world, e);
    let before = world.increment_change_tick();
    world.entity_mut(e).insert(NetCache(bytes, at, before));
}

/// Types whose `CanUseNetworkCache` override is always false.
const NEVER_CACHED: &[&str] =
    &["ApartmentBuilding", "BuildingPrivlidge", "DeepSeaManager", "DisplayingBoxStorage", "SleepingBag"];
/// Types whose `ShouldNetworkOwnerInfo` override is true.
const OWNER_INFO: &[&str] = &["CarvablePumpkin", "Drone", "PhotoFrame", "Signage", "SprayCanSpray_Freehand"];

/// port: AutoTurret.CanUseNetworkCache
#[crate::probe::hit]
fn auto_turret_can_use() -> bool {
    false
}

/// port: CodeLock.CanUseNetworkCache
#[crate::probe::hit]
fn code_lock_can_use() -> bool {
    false
}

/// port: BaseEntity.CanUseNetworkCache — not with owner info (its own per viewer); else `server.netcache` (true).
#[crate::probe::hit]
fn entity_can_use(world: &World, e: Entity) -> bool {
    let is = |t: &str| crate::deployable::ctx::is(world, e, t);
    if is("KeyLock") {
        return !key_lock_owner_info();
    }
    !OWNER_INFO.iter().any(|t| is(t))
}

/// port: KeyLock.ShouldNetworkOwnerInfo
#[crate::probe::hit]
fn key_lock_owner_info() -> bool {
    true
}

/// port: BaseNetworkable.CanUseNetworkCache — `server.netcache` (true), with BasePlayer's (an
/// admin viewer or the player's own connection: no) and BaseProjectile's (not to its owner)
/// overrides, and `ApartmentRoom`'s and `RentableShop`'s per-user rules ([`super::save_secrets::own_message`]).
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
    if is("AutoTurret") {
        return auto_turret_can_use();
    }
    if is("CodeLock") {
        return code_lock_can_use();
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
    entity_can_use(world, target) && !super::save_secrets::own_message(world, target, viewer)
}

/// `e`'s cache, if any, as filled at its current pose: a replay pin's correction of a pose vanilla
/// already had at the fill, so no `TransformChanged`.
pub fn repose(world: &mut World, e: Entity) {
    let at = pose(world, e);
    if let Some(mut c) = world.get_mut::<NetCache>(e) {
        c.1 = at;
    }
}

/// port: BaseNetworkable.InvalidateNetworkCache
#[crate::probe::hit]
pub fn invalidate(world: &mut World, e: Entity) {
    if let Ok(mut em) = world.get_entity_mut(e) {
        em.remove::<NetCache>();
    }
    if let Some(n) = world.get::<super::Networkable>(e) {
        crate::persist::boot_cache::cleared(world.id(), n.id.0);
    }
    invalidated(world, e);
}

/// port: BaseNetworkable.SendNetworkUpdate — its `InvalidateNetworkCache`, run by ours at the
/// frame's end: a cache filled after the call (e.g. Spawn's `SendNetworkUpdateImmediate`) survives,
/// as vanilla's queued update then sends it; `filled_after` is [`live`] while `NetworkDirty` was set.
#[crate::probe::hit]
pub fn invalidate_queued(world: &mut World, e: Entity, filled_after: bool) {
    if !filled_after && let Ok(mut em) = world.get_entity_mut(e) {
        em.remove::<NetCache>();
    }
    invalidated(world, e);
}

/// `NetworkDirty`'s insert hook cleared the save cache at the call; one built since stays.
fn invalidated(world: &mut World, e: Entity) {
    if let Some(n) = world.get::<super::Networkable>(e) {
        crate::animal::brain::livestock_save_cache::cleared(world.id(), n.id.0);
    }
    super::rust_log::log_entry(world, e, super::rust_log::EntryType::Network, 3, &|| "InvalidateNetworkCache".into());
}

/// `HasNetworkCache && CanUseNetworkCache(conn)`: a snapshot that needs no serialization (a
/// pinned pre-capture cache counts: `warm_cache`).
pub fn cached_for(world: &World, target: Entity, viewer: Entity, conn: ConnId) -> bool {
    (live(world, target).is_some() || super::warm_cache::pending(world, target)) && can_use(world, target, viewer, conn)
}
