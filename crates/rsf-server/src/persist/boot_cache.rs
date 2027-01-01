//! `BaseNetworkable._SaveCache`. Vanilla's `Bootstrap` runs `SaveRestore.GetSaveCache` once
//! booted, filling every saved entity's; a disk save (`WarmUpEntityCaches`, `WriteEntities`)
//! rebuilds only the caches an `InvalidateNetworkCache` cleared since. An entity never cleared
//! saves its old bytes: decay timers, clock fields as at the fill (a loaded loot countdown keeps
//! its saved remainder) and state changed without a network update (food spoiling's
//! `DeductTimeFromFoodItem(setDirty: false)`). On in det runs (`determinism::det`), off on a live
//! server (`+rsf.savecheck` turns it on); a recorded window, lockstep too, pins those fields from vanilla's saves instead.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;

use super::save_list::{SaveList, Slot};
use crate::deployable::ctx;
use crate::entity::{Networkable, contents_dirty, net_cache};
use crate::math::Vec3;
use crate::probe::V;

struct Kept {
    bytes: Arc<[u8]>,
    /// Where it was filled, for ours' moves that bypass `TransformChanged` ([`moved`]).
    pose: Option<(Vec3, Vec3)>,
    /// `flags` at the fill: after a Load only `SetFlagLocal` and `FlagsUpdateScope.Set` write them, and every
    /// `FlagsUpdateMode` clears the cache, so other flags now mean it was cleared.
    flags: i32,
}

struct Boot {
    world: WorldId,
    kept: HashMap<u64, Kept>,
}

thread_local! {
    // Gotcha: not a resource, as animal::brain::livestock::save_cache: the invalidate hook runs
    // while systems hold the world's resources
    static BOOT: RefCell<Option<Boot>> = const { RefCell::new(None) };
}

fn on(world: &World) -> bool {
    BOOT.with_borrow(|b| b.as_ref().is_some_and(|b| b.world == world.id()))
}

/// port: SaveRestore.GetSaveCache (Bootstrap) — every save-list entity's cache, built now.
#[crate::probe::hit]
pub fn build(world: &mut World) {
    start_empty(world);
    warm_up(world);
}

/// `WarmUpEntityCaches`, before a save writes: every cache cleared since its fill built again. A
/// no-op while caches are off.
pub fn warm_up(world: &mut World) {
    if !on(world) {
        return;
    }
    for e in live(world) {
        crate::entity::stream::get_save_cache(world, e);
    }
}

pub(super) fn live(world: &World) -> Vec<Entity> {
    world.get_resource::<SaveList>().map_or_else(Vec::new, |list| {
        list.iter().filter_map(|s| if let Slot::Live(e) = s { Some(*e) } else { None }).collect()
    })
}

/// `server.save`'s loop over `saveList`: each one's `InvalidateNetworkCache`.
pub fn invalidate_all(world: &mut World) {
    for e in live(world) {
        net_cache::invalidate(world, e);
    }
}

/// A live server: no recording pins its saves.
pub fn is_live(world: &World) -> bool {
    world.get_resource::<super::Persist>().is_some_and(|p| p.host_date)
        && world.get_resource::<crate::ServerConfig>().is_some_and(|c| c.pins.is_none())
}

/// `InvalidateNetworkCache` on net id `id`: its next save builds a new cache.
pub fn cleared(world: WorldId, id: u64) {
    BOOT.with_borrow_mut(|b| {
        if let Some(b) = b.as_mut().filter(|b| b.world == world) {
            b.kept.remove(&id);
        }
    });
}

/// No cache kept yet, and every build from now on is.
pub fn start_empty(world: &World) {
    BOOT.set(Some(Boot { world: world.id(), kept: HashMap::new() }));
}

/// Caches off, every one dropped.
pub(super) fn stop() {
    BOOT.set(None);
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "_SaveCache",
        read: |w, e| Some(kept(w, e).map_or(V::Null, |b| crate::entity::stream::Written(b.to_vec()).into())),
        set: None,
    }
}

/// `TransformChanged` runs for a `syncPosition` entity alone, on its position tick when ours has it.
fn moved(world: &World, e: Entity, at: Option<(Vec3, Vec3)>) -> bool {
    net_cache::moved_since(world, e, at)
        && world
            .get::<Networkable>(e)
            .is_some_and(|n| world.get_resource::<crate::truth::Prefabs>().is_some_and(|p| p.sync_position(n.prefab_id)))
}

/// `e`'s `_SaveCache`.
pub fn kept(world: &World, e: Entity) -> Option<Arc<[u8]>> {
    let id = world.get::<Networkable>(e)?.id.0;
    let (bytes, at, flags) = BOOT.with_borrow(|b| {
        let k = b.as_ref().filter(|b| b.world == world.id())?.kept.get(&id)?;
        Some((k.bytes.clone(), k.pose, k.flags))
    })?;
    (flags == ctx::flags(world, e) && !moved(world, e, at) && !contents_dirty::pending(world, e)).then_some(bytes)
}

/// `e`'s cache as a save just built it; a no-op while caches are off.
pub fn keep(world: &mut World, e: Entity, bytes: &[u8]) {
    if bytes.is_empty() || !on(world) {
        return;
    }
    contents_dirty::apply(world, e);
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let (pose, flags) = (net_cache::pose(world, e), ctx::flags(world, e));
    BOOT.with_borrow_mut(|b| {
        if let Some(b) = b {
            b.kept.insert(id, Kept { bytes: bytes.into(), pose, flags });
        }
    });
}
