//! `Facepunch.Pool` for the save messages whose fresh and pooled forms serialize differently: a
//! fresh one has null strings (not written), a pooled one `""` (`ResetToPool`). Each message goes
//! back to its pool after the save, so a pool only grows: it holds the most any one save took.

use std::sync::atomic::{AtomicUsize, Ordering};

use bevy_ecs::prelude::{Resource, World};
use rsf_proto::generated::protobuf::{Entity, PlayerNameID, RCEntity};

#[derive(Resource, Debug, Default)]
pub struct MessagePools {
    name_ids: AtomicUsize,
    rc_entities: AtomicUsize,
    /// Loaded records holding an `rcEntity`: SaveRestore.Load keeps every record's message until
    /// the load ends, then disposes them all (SaveRestore.cs:306), so the pool holds that many.
    loaded_rc: AtomicUsize,
    /// Markers' messages (VendingMachine.Save makes its own with `new`) and the loaded records'.
    vending: AtomicUsize,
    steering_wheels: AtomicUsize,
    player_boats: AtomicUsize,
    modular_cars: AtomicUsize,
    spawn_options: AtomicUsize,
}

/// `Pool.Get<RespawnInformation.SpawnOptions>()` for each of `n`: `nexusZone` as the pool leaves it. They all go back
/// after the send (`SendToPlayer`'s using) or the count (`HasRespawnOptions`).
pub fn pooled_nexus_zones(world: &World, n: usize) -> impl Iterator<Item = Option<String>> + use<> {
    let pooled = take(world, n, |p| &p.spawn_options);
    (0..n).map(move |i| (i < pooled).then(String::new))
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
    let pooled = take(world, 1, |p| &p.rc_entities) > 0;
    RCEntity { identifier, password: pooled.then(String::new), ..Default::default() }
}

/// `Pool.Get<ProtoBuf.VendingMachine>()`'s `translationToken`, as the pool leaves it.
pub fn pooled_vending_token(world: &World) -> Option<String> {
    (take(world, 1, |p| &p.vending) > 0).then(String::new)
}

/// The network's `steeringWheel.lockCode`, as the pool leaves it: PlayerBoatLock.Save sets it for the disk only.
pub fn pooled_wheel_code(world: &World) -> Option<String> {
    (take(world, 1, |p| &p.steering_wheels) > 0).then(String::new)
}

/// The network's `playerBoat.lockCode`, as the pool leaves it: PlayerBoat.Save never sets it.
pub fn pooled_boat_code(world: &World) -> Option<String> {
    (take(world, 1, |p| &p.player_boats) > 0).then(String::new)
}

/// `modularCar.lockCode` as the pool leaves it: ModularCarCodeLock.Save sets it for the disk only.
pub fn pooled_car_code(world: &World) -> Option<String> {
    (take(world, 1, |p| &p.modular_cars) > 0).then(String::new)
}

/// A loaded record's messages with a lock code: disposed at the load's end, as [`note_loaded_rc`]'s.
pub fn note_loaded_locks(world: &mut World, disk: &Entity) {
    let p = world.get_resource_or_init::<MessagePools>();
    p.steering_wheels.fetch_max(usize::from(disk.steering_wheel.is_some()), Ordering::Relaxed);
    p.player_boats.fetch_max(usize::from(disk.player_boat.is_some()), Ordering::Relaxed);
    p.modular_cars.fetch_max(usize::from(disk.modular_car.is_some()), Ordering::Relaxed);
}

/// A loaded record that holds a `vendingMachine`: disposed at the load's end, as [`note_loaded_rc`]'s.
pub fn note_loaded_vending(world: &mut World) {
    world.get_resource_or_init::<MessagePools>().vending.fetch_max(1, Ordering::Relaxed);
}

/// A loaded record that holds an `rcEntity` (see [`MessagePools::loaded_rc`]).
pub fn note_loaded_rc(world: &mut World) {
    let p = world.get_resource_or_init::<MessagePools>();
    let n = p.loaded_rc.fetch_add(1, Ordering::Relaxed) + 1;
    p.rc_entities.fetch_max(n, Ordering::Relaxed);
}

/// The pool as a vector's call starts: `recorded`, else what its pre saves gave back. Whether [`hold_name_ids`] may count
/// on it: an unrecorded pool whose pre saves got `""` holds more than they show.
pub fn prime_name_ids(world: &mut World, recorded: Option<usize>, pre: &[Entity]) -> bool {
    let n = recorded.unwrap_or_else(|| pre.iter().map(|m| users(m).len()).max().unwrap_or(0));
    world.get_resource_or_init::<MessagePools>().name_ids.store(n, Ordering::Relaxed);
    recorded.is_some() || !pre.iter().flat_map(users).any(|u| u.username.is_some())
}

/// `msg` is not disposed until after the vector's post saves: they do without its ids.
pub fn hold_name_ids(world: &World, msg: &Entity) {
    if let Some(p) = world.get_resource::<MessagePools>() {
        p.name_ids.store(p.name_ids.load(Ordering::Relaxed).saturating_sub(users(msg).len()), Ordering::Relaxed);
    }
}

fn users(m: &Entity) -> &[PlayerNameID] {
    match (&m.autoturret, &m.building_privilege) {
        (Some(a), _) => &a.users,
        (_, Some(b)) => &b.users,
        _ => &[],
    }
}
