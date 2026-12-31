//! `BaseVehicle`'s own state: its flag getters, pose, mount points and recent drivers.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::base::flags::{self, IN_USE, LOCKED, RESERVED7};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep;

#[path = "owner.rs"]
pub mod owner;

/// port: BaseVehicle.AnyMounted — `InUse` (`mount::update_mount_flags`).
#[crate::probe::hit]
pub fn any_mounted(world: &World, v: Entity) -> bool {
    flags::has(world, v, IN_USE)
}

/// port: BaseVehicle.PlayerIsMounted — the player's `GetMountedVehicle` (its seat's
/// `VehicleParent`) is this one. A mountable that is no vehicle (MLRS) takes the base's.
#[crate::probe::hit]
pub fn player_is_mounted(world: &World, v: Entity, player: Entity) -> bool {
    if !is_a(world, v, "BaseVehicle") {
        return mountable_player_is_mounted(world, v, player);
    }
    world.get::<super::Mounted>(player).and_then(|m| vehicle_parent(world, m.seat)) == Some(v)
}

/// port: BaseMountable.PlayerIsMounted — the player's `GetMounted` is this one.
#[crate::probe::hit]
pub fn mountable_player_is_mounted(world: &World, m: Entity, player: Entity) -> bool {
    world.get::<super::Mounted>(player).is_some_and(|x| x.seat == m)
}

/// port: BaseVehicle.IsStationary
#[crate::probe::hit]
pub fn is_stationary(world: &World, v: Entity) -> bool {
    flags::has(world, v, RESERVED7)
}

/// port: BaseVehicle.IsMoving
#[crate::probe::hit]
pub fn is_moving(world: &World, v: Entity) -> bool {
    !flags::has(world, v, RESERVED7)
}

/// port: BaseVehicle.OnlyOwnerAccessible
#[crate::probe::hit]
pub fn only_owner_accessible(world: &World, v: Entity) -> bool {
    flags::has(world, v, LOCKED)
}

/// port: BaseVehicle.IsFlipped — the body's world rotation.
#[crate::probe::hit]
pub fn is_flipped(world: &World, v: Entity) -> bool {
    let (_, q) = crate::entity::bounds::world_frame(world, v);
    rsf_vehicle::base::is_flipped(q.rotate(rsf_physics::v3(0.0, 1.0, 0.0)).y)
}

/// port: BaseVehicle.GetLocalVelocityServer — `rigidBody.linearVelocity`: the pinned track's, else the PhysX body's (no
/// body: zero).
#[crate::probe::hit]
pub fn local_velocity_server(world: &World, v: Entity) -> rsf_physics::Vec3 {
    if let Some(track) = world.get::<super::track::Track>(v) {
        return track.velocity().unwrap_or(rsf_physics::Vec3::ZERO);
    }
    #[cfg(feature = "physx")]
    if let Some((velocity, _)) = crate::item_physics::physx::push::motion(world, v) {
        return velocity;
    }
    rsf_physics::Vec3::ZERO
}

/// `childVehicles`: the non-root vehicles (car modules) parented to `v`, in net id order.
fn child_vehicles(world: &mut World, v: Entity) -> Vec<Entity> {
    crate::vehicle::engine::car::children(world, v, "BaseVehicleModule")
}

/// port: BaseVehicle.HasMountPoints — its prefab's `mountPoints`, else a child vehicle's
/// (`allMountPoints` not empty; no call to theirs).
#[crate::probe::hit]
pub fn has_mount_points(world: &mut World, v: Entity) -> bool {
    let own = super::prefab(world, v).and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|f| !f.mount_points.is_empty());
    let has_points = |w: &World, e: Entity| super::prefab(w, e).and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|f| !f.mount_points.is_empty());
    own || child_vehicles(world, v).into_iter().any(|c| has_points(world, c))
}

/// port: BaseVehicleModule.get_Vehicle — set by `ModuleAdded` on a car's socket: the modular
/// vehicle it is parented to.
#[crate::probe::hit]
pub fn module_vehicle(world: &World, module: Entity) -> Option<Entity> {
    crate::entity::bounds::parent_entity(world, module).filter(|&p| super::prefab(world, p).is_some_and(|i| i.is("BaseModularVehicle")))
}

/// port: BaseVehicleModule.get_IsOnAVehicle
#[crate::probe::hit]
pub fn is_on_a_vehicle(world: &World, module: Entity) -> bool {
    module_vehicle(world, module).is_some()
}

/// port: BaseVehicle.PrePlayerDismount — empty; every override calls it first (AttackHelicopter's
/// is `engine::attack::pre_player_dismount`).
#[crate::probe::hit]
pub fn pre_player_dismount() {}

/// port: BaseVehicle.get_allMountPoints — its own seats, then each child vehicle's (the
/// `Enumerable`'s walk), with their `isDriver`.
#[crate::probe::hit(vector = all_mount_points_vector)]
pub fn all_mount_points(world: &mut World, v: Entity) -> Vec<(Entity, bool)> {
    let mut out: Vec<(Entity, bool)> = super::seats_of(world, v).into_iter().map(|s| (s, super::is_driver_seat(world, v, s))).collect();
    for c in child_vehicles(world, v) {
        out.extend(all_mount_points(world, c));
    }
    out
}

/// Vanilla records each `MountPointInfo` as null: only the count compares.
fn all_mount_points_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    let e = crate::vector::host(world, v)?;
    Ok(Some(crate::vector::Json::Array(vec![crate::vector::Json::Null; all_mount_points(world, e).len()])))
}

/// port: BaseVehicle.GetDriver — the first driver mount point's rider; without mount points, its
/// own.
#[crate::probe::hit]
pub fn get_driver(world: &mut World, v: Entity) -> Option<Entity> {
    if !has_mount_points(world, v) {
        return super::mount::get_mounted(world, v);
    }
    for (seat, driver) in all_mount_points(world, v) {
        if driver && let Some(p) = super::mount::get_mounted(world, seat) {
            return Some(p);
        }
    }
    None
}

fn is_a(world: &World, e: Entity, class: &str) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is(class))
}

fn parent_vehicle(world: &World, e: Entity) -> Option<Entity> {
    super::parent_of(world, e).filter(|&p| is_a(world, p, "BaseVehicle"))
}

/// `VehicleParent()` by class.
pub fn vehicle_parent(world: &World, seat: Entity) -> Option<Entity> {
    if is_a(world, seat, "BaseVehicleModule") {
        module_vehicle_parent(world, seat)
    } else if is_a(world, seat, "BaseVehicle") {
        base_vehicle_parent()
    } else if is_a(world, seat, "BaseVehicleMountPoint") {
        mount_point_vehicle_parent(world, seat)
    } else if is_a(world, seat, "SlotMachine") {
        slot_machine_vehicle_parent()
    } else {
        super::dismount_pos::mountable_vehicle_parent(world, seat)
    }
}

/// port: SlotMachine.VehicleParent
#[crate::probe::hit]
fn slot_machine_vehicle_parent() -> Option<Entity> {
    None
}

/// port: BaseVehicleMountPoint.VehicleParent — the parent vehicle, up to the first `IsVehicleRoot`
/// (or the last vehicle parent).
#[crate::probe::hit]
fn mount_point_vehicle_parent(world: &World, seat: Entity) -> Option<Entity> {
    if super::dismount_pos::ignores_vehicle_parent(world, seat) {
        return None;
    }
    let mut v = parent_vehicle(world, seat)?;
    while !is_vehicle_root(world, v) {
        match parent_vehicle(world, v) {
            Some(p) => v = p,
            None => break,
        }
    }
    Some(v)
}

/// port: BaseVehicle.VehicleParent
#[crate::probe::hit]
fn base_vehicle_parent() -> Option<Entity> {
    None
}

/// port: BaseVehicleModule.VehicleParent — `GetParentEntity() as BaseVehicle`.
#[crate::probe::hit]
fn module_vehicle_parent(world: &World, module: Entity) -> Option<Entity> {
    parent_vehicle(world, module)
}

/// `IsVehicleRoot()` by class.
pub fn is_vehicle_root(world: &World, v: Entity) -> bool {
    if is_a(world, v, "BaseVehicleModule") { module_is_vehicle_root() } else { base_vehicle_is_vehicle_root() }
}

/// port: BaseVehicle.IsVehicleRoot
#[crate::probe::hit]
fn base_vehicle_is_vehicle_root() -> bool {
    true
}

/// port: BaseVehicleModule.IsVehicleRoot
#[crate::probe::hit]
fn module_is_vehicle_root() -> bool {
    false
}

/// `recentDrivers`: every player who dismounted in the last 3 s chain, oldest first.
#[derive(Component, Debug, Clone, Default)]
pub struct RecentDrivers(VecDeque<Entity>);

const CLEAR_RECENT_DRIVER_DELAY: f32 = 3.0;
pub const CLEAR_RECENT_DRIVER: &str = "BaseVehicle.ClearRecentDriver";

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "recentDrivers",
        read: |w, e| {
            let is = super::prefab(w, e).is_some_and(|i| i.is("BaseVehicle"));
            is.then(|| {
                let ids: Vec<serde_json::Value> = w.get::<RecentDrivers>(e).map(|r| r.0.iter().map(|&p| crate::probe::V::ent(w, p).json()).collect()).unwrap_or_default();
                crate::probe::V::Json(ids.into())
            })
        },
        set: Some(|w, e, v| {
            let ids = v.as_array().ok_or_else(|| format!("not a list: {v}"))?;
            let ps = ids.iter().map(|x| crate::vector::net_entity(w, x)?.ok_or_else(|| "null driver".to_string())).collect::<Result<VecDeque<_>, _>>()?;
            w.entity_mut(e).insert(RecentDrivers(ps));
            Ok(())
        }),
    }
}

/// port: BaseVehicle.PlayerDismounted — any rider, driver or not.
#[crate::probe::hit]
pub fn player_dismounted(world: &mut World, v: Entity, player: Entity) {
    let Ok(mut ent) = world.get_entity_mut(v) else { return };
    match ent.get_mut::<RecentDrivers>() {
        Some(mut r) => r.0.push_back(player),
        None => {
            ent.insert(RecentDrivers(VecDeque::from([player])));
        }
    }
    if !invoke_lockstep::pending(world, v, Invoke::ClearRecentDriver) {
        invoke_lockstep::invoke(world, v, Invoke::ClearRecentDriver, CLEAR_RECENT_DRIVER_DELAY);
    }
}

/// port: BaseVehicle.ClearRecentDriver
#[crate::probe::hit]
pub fn clear_recent_driver(world: &mut World, v: Entity) {
    let Some(mut r) = world.get_mut::<RecentDrivers>(v) else { return };
    r.0.pop_front();
    if !r.0.is_empty() {
        invoke_lockstep::invoke(world, v, Invoke::ClearRecentDriver, CLEAR_RECENT_DRIVER_DELAY);
    }
}

/// port: BaseVehicle.GetPlayerDamageInitiator — the driver, else the oldest recent driver (a
/// destroyed one is Unity-null: none).
#[crate::probe::hit]
pub fn player_damage_initiator(world: &mut World, v: Entity) -> Option<Entity> {
    // HasDriver: `Reserved17` (`UpdateMountFlags`' HasDriverSlow)
    if flags::has(world, v, flags::RESERVED17) {
        return get_driver(world, v);
    }
    let first = world.get::<RecentDrivers>(v)?.0.front().copied()?;
    world.get_entity(first).is_ok().then_some(first)
}
