//! Lockstep's boot-built save caches. Vanilla's `Bootstrap` runs `SaveRestore.GetSaveCache` once
//! booted, filling every saved entity's `_SaveCache`; a disk save (`WarmUpEntityCaches`,
//! `WriteEntities`) rebuilds only the caches an `InvalidateNetworkCache` cleared since. An entity
//! never cleared saves its boot bytes: clock fields as at boot (a loaded loot countdown keeps its
//! saved remainder) and state changed without a network update (food spoiling's
//! `DeductTimeFromFoodItem(setDirty: false)`). Det runs only (`determinism::det`): a recorded window, lockstep too, pins those fields from vanilla's saves instead.

use std::cell::RefCell;
use std::collections::HashMap;

use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::{Limits, Message};

use super::save_list::{SaveList, Slot};
use crate::entity::Networkable;
use crate::entity::save::{SaveInfo, save};
use crate::entity::stream::Written;
use crate::probe::V;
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

/// port: SaveRestore.GetSaveCache (Bootstrap) — every save-list entity's cache, built now on a det
/// run's boot; a no-op otherwise.
#[crate::probe::hit]
pub fn build(world: &World) {
    if !crate::determinism::det(world) {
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

/// No cache kept yet, and every build from now on is (a vector's `_SaveCache`).
pub fn start_empty(world: &World) {
    BOOT.set(Some(Boot { world: world.id(), kept: HashMap::new() }));
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "_SaveCache",
        read: |w, e| Some(kept(w, e).map_or(V::Null, |b| Written(b).into())),
        set: None,
    }
}

/// `e`'s kept record as `_SaveCache` holds it.
pub fn kept(world: &World, e: Entity) -> Option<Vec<u8>> {
    record(world, world.get::<Networkable>(e)?.id.0)?.to_bytes().ok()
}

/// `e`'s cache as a det run's save just built it; a no-op otherwise.
pub fn keep(world: &World, e: Entity, bytes: &[u8]) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    BOOT.with_borrow_mut(|b| {
        if let Some(b) = b.as_mut().filter(|b| b.world == world.id())
            && let Ok(rec) = ProtoEntity::decode(bytes, Limits::NONE)
        {
            b.kept.insert(id, rec);
        }
    });
}

/// Net id `id`'s built record while its cache is kept.
pub fn record(world: &World, id: u64) -> Option<ProtoEntity> {
    BOOT.with_borrow(|b| b.as_ref().filter(|b| b.world == world.id())?.kept.get(&id).cloned())
}
