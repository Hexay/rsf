//! `Facepunch.Pool` for the save messages whose fresh and pooled forms serialize differently: a
//! fresh one has null strings (not written), a pooled one `""` (`ResetToPool`). Each message goes
//! back to its pool after the save, so a pool only grows: it holds the most any one save took.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{PlayerNameID, RCEntity};

#[derive(Resource, Debug, Default)]
pub struct MessagePools {
    name_ids: AtomicUsize,
    rc_entities: AtomicUsize,
    /// A loaded record held an `rcEntity`: a live snapshot's (`SpawnPins::live_save`) was written
    /// through the running server's pool, so that pool holds one.
    loaded_rc: AtomicBool,
}

/// Takes `n` from `pool(world)`: how many of them come back pooled.
fn take(world: &World, n: usize, pool: fn(&MessagePools) -> &AtomicUsize) -> usize {
    world.get_resource::<MessagePools>().map_or(0, |p| pool(p).fetch_max(n, Ordering::Relaxed))
}

/// `Pool.Get<PlayerNameID>()` per user (`userid` set, `username` as the pool leaves it).
pub fn pooled_name_ids(world: &World, users: impl IntoIterator<Item = u64>) -> Vec<PlayerNameID> {
    let users: Vec<u64> = users.into_iter().collect();
    let pooled = take(world, users.len(), |p| &p.name_ids);
    users.into_iter().enumerate().map(|(i, userid)| PlayerNameID { username: (i < pooled).then(String::new), userid }).collect()
}

/// `Pool.Get<RCEntity>()` with `identifier` set; `password` as the pool leaves it.
pub fn pooled_rc_entity(world: &World, identifier: Option<String>) -> RCEntity {
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    let snapshot = live && world.get_resource::<MessagePools>().is_some_and(|p| p.loaded_rc.load(Ordering::Relaxed));
    let pooled = take(world, 1, |p| &p.rc_entities) > 0 || snapshot;
    RCEntity { identifier, password: pooled.then(String::new), ..Default::default() }
}

/// A loaded record that holds an `rcEntity` (see [`MessagePools::loaded_rc`]).
pub fn note_loaded_rc(world: &mut World) {
    world.get_resource_or_init::<MessagePools>().loaded_rc.store(true, Ordering::Relaxed);
}

/// A vector's pre saves went through vanilla's pools: they hold at least `name_ids`.
pub fn prime_name_ids(world: &mut World, name_ids: usize) {
    world.get_resource_or_init::<MessagePools>().name_ids.fetch_max(name_ids, Ordering::Relaxed);
}
