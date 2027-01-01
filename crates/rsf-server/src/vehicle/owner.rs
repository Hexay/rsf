//! A vehicle's owner entry (`creatorEntity`, the safe area `SetupOwner` gives a spawner's
//! vehicle, `vehicle::spawner`) and `MountEligable` with its type overrides.

use bevy_ecs::prelude::*;

use super::only_owner_accessible;
use crate::base::flags::{self, BROKEN, LOCKED, RESERVED17};

#[path = "owner_vector.rs"]
mod vector;

/// `creatorEntity`, `safeAreaOrigin`, `safeAreaRadius`, `spawnTime`; none = the field defaults
/// (null, zero, 0, -1).
#[derive(Component, Debug, Clone, Copy)]
pub struct OwnerEntry {
    pub creator: Option<Entity>,
    pub safe_origin: rsf_physics::Vec3,
    pub safe_radius: f32,
    pub spawn_time: f32,
}

impl Default for OwnerEntry {
    fn default() -> Self {
        Self { creator: None, safe_origin: rsf_physics::Vec3::ZERO, safe_radius: 0.0, spawn_time: -1.0 }
    }
}

/// `creatorEntity`.
pub fn creator(world: &World, v: Entity) -> Option<Entity> {
    world.get::<OwnerEntry>(v).and_then(|o| o.creator)
}

/// `creatorEntity = creator`, the rest of the entry kept (or the field defaults).
pub fn set_creator(world: &mut World, v: Entity, creator: Option<Entity>) {
    let o = world.get::<OwnerEntry>(v).copied().unwrap_or_default();
    world.entity_mut(v).insert(OwnerEntry { creator, ..o });
}

/// port: BaseVehicle.SetupOwner — no `BaseGameMode` in ours: `Locked` always on (sent).
/// `OwnerID` goes to the disk record (`ownerInfo`).
#[crate::probe::hit]
pub fn setup_owner(world: &mut World, v: Entity, owner: Entity, new_safe_area_origin: rsf_physics::Vec3, new_safe_area_radius: f32) {
    if world.get::<crate::entity::player::Player>(owner).is_none() {
        return;
    }
    let spawn_time = crate::autoturret::realtime(world) as f32;
    let userid = crate::teams::userid(world, owner);
    let owner_info = Some(Box::new(rsf_proto::generated::protobuf::OwnerInfo { steamid: userid }));
    world.entity_mut(v).entry::<crate::persist::disk::DiskOnly>().or_default().get_mut().0.owner_info = owner_info;
    world.entity_mut(v).insert(OwnerEntry { creator: Some(owner), safe_origin: new_safe_area_origin, safe_radius: new_safe_area_radius, spawn_time });
    flags::set(world, v, LOCKED, true);
}

/// port: BaseVehicle.IsDespawnEligable
/// port: HotAirBalloon.IsDespawnEligable
#[crate::probe::hit]
pub fn is_despawn_eligable(world: &World, v: Entity) -> bool {
    let spawn_time = world.get::<OwnerEntry>(v).map_or(-1.0, |o| o.spawn_time);
    spawn_time == -1.0 || spawn_time + 300.0 < crate::autoturret::realtime(world) as f32
}

/// port: BaseVehicle.IsSafe — owner-locked and still inside its safe area.
#[crate::probe::hit]
pub fn is_safe(world: &World, v: Entity) -> bool {
    let Some(o) = world.get::<OwnerEntry>(v) else { return false };
    only_owner_accessible(world, v) && crate::math::unity::distance_v(o.safe_origin, crate::entity::bounds::world_frame(world, v).0) <= o.safe_radius
}

/// port: BaseVehicle.OnAttacked — no damage but Decay to a vehicle its owner left in its safe area; the rest of the
/// attack is the caller's. TODO: `BeenAttacked` (`BoatAI`'s).
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, v: Entity, info: &mut crate::combat::hit::HitInfo) {
    if is_safe(world, v) && !info.damage_types.has(crate::combat::damage::DECAY) {
        info.damage_types.scale_all(0.0);
    }
}

/// port: BaseVehicle.VehicleFixedUpdate's safe-area part — an owner-locked vehicle outside its
/// safe area loses its owner entry.
#[crate::probe::hit]
pub fn check_safe_area(world: &mut World, v: Entity) {
    // no entry: a live snapshot's Locked vehicle, whose real area ours never saw
    let Some(o) = world.get::<OwnerEntry>(v).copied() else { return };
    let pos = crate::entity::bounds::world_frame(world, v).0;
    if only_owner_accessible(world, v) && o.safe_radius != -1.0 && crate::math::unity::distance_v(pos, o.safe_origin) > o.safe_radius {
        clear_owner_entry(world, v);
    }
}

/// port: BaseVehicle.ClearOwnerEntry — no creator, `Locked` off (sent), no safe area.
#[crate::probe::hit]
pub fn clear_owner_entry(world: &mut World, v: Entity) {
    let spawn_time = world.get::<OwnerEntry>(v).map_or(-1.0, |o| o.spawn_time);
    world.entity_mut(v).insert(OwnerEntry { safe_radius: -1.0, spawn_time, ..OwnerEntry::default() });
    flags::set(world, v, LOCKED, false);
}

/// A loaded vehicle's `PostServerLoad` (`persist::load::post_load`).
pub fn post_load(world: &mut World, v: Entity) {
    // a replay window's (or vector bench's) save is a running vanilla's: its own boot cleared it long before
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    if !live && is(world, v, "BaseVehicle") {
        post_server_load(world, v);
    }
    if is(world, v, "BatteringRam") {
        crate::vehicle::ram_door::post_server_load(world, v, live);
    }
}

/// port: BaseVehicle.PostServerLoad's `ClearOwnerEntry` (a saved owner lock never survives a
/// load) and `CheckAndSpawnMountPoints`. TODO(exact): the transfer-protection invoke.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, v: Entity) {
    clear_owner_entry(world, v);
    crate::children::mount_points::check_and_spawn_mount_points(world, v);
}

/// `HasDriver` of a root vehicle: `Reserved17`.
fn has_driver(world: &World, v: Entity) -> bool {
    flags::has(world, v, RESERVED17)
}

/// `rigidBody.linearVelocity.magnitude` (`GetLocalVelocityServer`'s, without its call).
fn speed(world: &World, v: Entity) -> f32 {
    world.get::<super::super::track::Track>(v).and_then(|t| t.velocity()).map_or(0.0, crate::math::unity::magnitude)
}

fn is(world: &World, v: Entity, t: &str) -> bool {
    super::super::prefab(world, v).is_some_and(|i| i.is(t))
}

/// `MountEligable`'s virtual dispatch on the vehicle's type.
pub fn mount_eligable(world: &mut World, v: Entity, player: Entity) -> bool {
    if is(world, v, "ModularCar") {
        modular_car_mount_eligable(world, v, player)
    } else if is(world, v, "BaseModularVehicle") {
        modular_mount_eligable(world, v, player)
    } else if is(world, v, "MotorRowboat") {
        motor_rowboat_mount_eligable(world, v, player)
    } else if is(world, v, "TrainCar") {
        train_car_mount_eligable(world, v, player)
    } else {
        base_mount_eligable(world, v, player)
    }
}

/// port: BaseVehicle.MountEligable — an owner-locked vehicle takes its creator and the creator's
/// team only; a module asks its vehicle (`BaseVehicleModule.VehicleParent`).
#[crate::probe::hit]
fn base_mount_eligable(world: &mut World, v: Entity, player: Entity) -> bool {
    // OnlyOwnerAccessible inlined (vanilla's trace has no call)
    if let Some(creator) = world.get::<OwnerEntry>(v).and_then(|o| o.creator)
        && flags::has(world, v, LOCKED)
        && player != creator
        && world.get::<crate::entity::player::Player>(creator).is_some()
        && !creator_team_has(world, creator, player)
    {
        return false;
    }
    let parent = if is(world, v, "BaseVehicleModule") { super::super::parent_of(world, v).filter(|&p| is(world, p, "BaseVehicle")) } else { None };
    parent.is_none_or(|p| mount_eligable(world, p, player))
}

fn creator_team_has(world: &World, creator: Entity, player: Entity) -> bool {
    let team = crate::teams::current_team(world, creator);
    let id = crate::teams::userid(world, player);
    crate::teams::find(world, team).is_some_and(|t| t.members.contains(&id))
}

/// port: MotorRowboat.MountEligable — not dying (`Broken`), not driven at 5 m/s or more.
#[crate::probe::hit]
fn motor_rowboat_mount_eligable(world: &mut World, v: Entity, player: Entity) -> bool {
    !flags::has(world, v, BROKEN) && !(speed(world, v) >= 5.0 && has_driver(world, v)) && base_mount_eligable(world, v, player)
}

/// port: TrainCar.MountEligable
#[crate::probe::hit]
fn train_car_mount_eligable(world: &mut World, v: Entity, player: Entity) -> bool {
    !crate::combat::state::is_dead(world, v) && base_mount_eligable(world, v, player)
}

/// port: BaseModularVehicle.MountEligable — alive, not driven at 2 m/s or more.
#[crate::probe::hit]
fn modular_mount_eligable(world: &mut World, v: Entity, player: Entity) -> bool {
    base_mount_eligable(world, v, player) && !crate::combat::state::is_dead(world, v) && !(has_driver(world, v) && speed(world, v) >= 2.0)
}

/// port: ModularCar.MountEligable — the ideal seat's module not lockable, else `PlayerCanUseThis`
/// (Door).
#[crate::probe::hit]
fn modular_car_mount_eligable(world: &mut World, v: Entity, player: Entity) -> bool {
    if !modular_mount_eligable(world, v, player) {
        return false;
    }
    let ideal = super::super::mount_anchor::ideal_seat(world, v, player);
    super::super::modular_car::lock::mount_eligible(world, v, ideal, player)
}
