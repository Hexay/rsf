//! Lockstep's boot-built save caches. Vanilla's `Bootstrap` runs `SaveRestore.GetSaveCache` once
//! booted, filling every saved entity's `_SaveCache`; a disk save (`WarmUpEntityCaches`,
//! `WriteEntities`) rebuilds only the caches an `InvalidateNetworkCache` cleared since. An entity
//! never cleared saves its boot bytes: clock fields as at boot (a loaded loot countdown keeps its
//! saved remainder) and state changed without a network update (food spoiling's
//! `DeductTimeFromFoodItem(setDirty: false)`). Det runs only (`rsf.detseed`, which only the det
//! runner sets): a recorded window, lockstep too, pins those fields from vanilla's saves instead.

use std::cell::RefCell;
use std::collections::HashMap;

use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::save_list::{SaveList, Slot};
use crate::entity::Networkable;
use crate::entity::save::{SaveInfo, save};
use crate::sim::SimTime;

struct Boot {
    world: WorldId,
    kept: HashMap<u64, ProtoEntity>,
}

thread_local! {
    // Gotcha: not a resource, as animal::brain::livestock::save_cache: the invalidate hook runs
    // while systems hold the world's resources
    static BOOT: RefCell<Option<Boot>> = const { RefCell::new(None) };
}

/// port: SaveRestore.GetSaveCache (Bootstrap) — every save-list entity's cache, built now (`det`:
/// a det run's boot).
#[crate::probe::hit]
pub fn build(world: &World, det: bool) {
    if !det {
        return;
    }
    let clock = world.resource::<SimTime>();
    let info = SaveInfo::disk(clock.seconds(), clock.frame);
    let kept = world.get_resource::<SaveList>().map_or_else(HashMap::new, |list| {
        list.iter()
            .filter_map(|s| match s {
                Slot::Live(e) => Some((world.get::<Networkable>(*e)?.id.0, save(world, *e, info)?)),
                Slot::Dormant(_) => None,
            })
            .collect()
    });
    BOOT.set(Some(Boot { world: world.id(), kept }));
}

/// `InvalidateNetworkCache` on net id `id`: its next save builds a new cache.
pub fn cleared(world: WorldId, id: u64) {
    BOOT.with_borrow_mut(|b| {
        if let Some(b) = b.as_mut().filter(|b| b.world == world) {
            b.kept.remove(&id);
        }
    });
}

/// Net id `id`'s boot-built record while its cache is kept.
pub fn record(world: &World, id: u64) -> Option<ProtoEntity> {
    BOOT.with_borrow(|b| b.as_ref().filter(|b| b.world == world.id())?.kept.get(&id).cloned())
}
