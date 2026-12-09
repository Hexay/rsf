//! Lockstep's boot-built save caches. Vanilla's `Bootstrap` runs `SaveRestore.GetSaveCache` once
//! booted, filling every saved entity's `_SaveCache`; a disk save (`WarmUpEntityCaches`,
//! `WriteEntities`) rebuilds only the caches an `InvalidateNetworkCache` cleared since. An entity
//! never cleared saves as it was at boot: its clock fields read the boot's `cachedTime` (a loaded
//! loot countdown keeps its saved remainder). Det runs only: a recorded window (lockstep too) pins
//! those fields from vanilla's saves instead.

use std::cell::RefCell;
use std::collections::HashSet;

use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;

use super::save_list::{SaveList, Slot};
use crate::entity::Networkable;
use crate::entity::save::SaveInfo;
use crate::sim::SimTime;

struct Boot {
    world: WorldId,
    info: SaveInfo,
    kept: HashSet<u64>,
}

thread_local! {
    // Gotcha: not a resource, as animal::brain::livestock::save_cache: the invalidate hook runs
    // while systems hold the world's resources
    static BOOT: RefCell<Option<Boot>> = const { RefCell::new(None) };
}

/// port: SaveRestore.GetSaveCache (Bootstrap) — every save-list entity's cache, built now.
#[crate::probe::hit]
pub fn build(world: &World) {
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.pins_world() || p.live_save) {
        return;
    }
    let clock = world.resource::<SimTime>();
    let info = SaveInfo::disk(clock.seconds(), clock.frame);
    let kept = world.get_resource::<SaveList>().map_or_else(HashSet::new, |list| {
        list.iter()
            .filter_map(|s| match s {
                Slot::Live(e) => world.get::<Networkable>(*e).map(|n| n.id.0),
                Slot::Dormant(_) => None,
            })
            .collect()
    });
    BOOT.set(Some(Boot { world: world.id(), info, kept }));
}

/// `InvalidateNetworkCache` on net id `id`: its next save builds a new cache.
pub fn cleared(world: WorldId, id: u64) {
    BOOT.with_borrow_mut(|b| {
        if let Some(b) = b.as_mut().filter(|b| b.world == world) {
            b.kept.remove(&id);
        }
    });
}

/// The `SaveInfo` net id `id`'s disk record was built with: the boot's while its cache is kept.
pub fn info(world: &World, id: u64, now: SaveInfo) -> SaveInfo {
    BOOT.with_borrow(|b| match b {
        Some(b) if b.world == world.id() && b.kept.contains(&id) => b.info,
        _ => now,
    })
}
