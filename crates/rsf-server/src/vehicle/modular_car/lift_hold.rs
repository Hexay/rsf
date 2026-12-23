//! What a car lift does to a modular car (BaseModularVehicle's `disablePhysics`, `inEditableLocation`,
//! `immuneToDecay`) and what it asks of one.

use bevy_ecs::prelude::*;

use crate::base::flags::{self, RESERVED6};
use crate::combat::state::is_dead;
use crate::entity::NetworkDirty;
use crate::vehicle::attached_modules::attached;
use crate::vehicle::base_vehicle::{all_mount_points, any_mounted};
use crate::vehicle::engine::Engine;

fn car(world: &World, e: Entity) -> Option<&rsf_vehicle::car::Car> {
    world.get::<Engine>(e).map(|en| &en.0.car)
}

/// `rigidBody.isKinematic`: off since ServerInit unless `disablePhysics`.
pub fn is_kinematic(world: &World, e: Entity) -> bool {
    car(world, e).is_some_and(|c| c.disable_physics)
}

/// port: BaseModularVehicle.DisablePhysics
#[crate::probe::hit]
pub fn disable_physics(world: &mut World, e: Entity) {
    set_physics(world, e, false);
}

/// port: BaseModularVehicle.EnablePhysics
#[crate::probe::hit]
pub fn enable_physics(world: &mut World, e: Entity) {
    set_physics(world, e, true);
}

fn set_physics(world: &mut World, e: Entity, on: bool) {
    let failed = {
        let Some(mut en) = world.get_mut::<Engine>(e) else { return };
        let c = &mut en.0.car;
        c.disable_physics = !on;
        if c.live_body { c.body.unity_set_kinematic(!on).err() } else { None }
    };
    if let Some(why) = failed {
        crate::vehicle::car_sync::failed(world, e, &why);
    }
    #[cfg(feature = "physx")]
    crate::item_physics::physx::car_hold::set_kinematic(world, e, !on);
}

/// `rigidBody.WakeUp()`: a kinematic body doesn't sleep.
#[cfg_attr(not(feature = "physx"), allow(unused_variables))]
pub fn wake(world: &mut World, e: Entity) {
    #[cfg(feature = "physx")]
    crate::item_physics::physx::car_hold::wake(world, e);
}

/// port: BaseModularVehicle.CouldBeEdited — nobody (player or NPC) on any of its seats, and alive.
#[crate::probe::hit]
pub fn could_be_edited(world: &mut World, e: Entity) -> bool {
    let ridden = any_mounted(world, e) || all_mount_points(world, e).into_iter().any(|(s, _)| crate::vehicle::mount::mounted_on(world, s).is_some());
    !ridden && !is_dead(world, e)
}

fn module_is(world: &World, module: Entity, test: impl Fn(&crate::truth::prefabs::PrefabInfo) -> bool) -> bool {
    crate::vehicle::prefab(world, module).is_some_and(test)
}

/// port: ModularCar.HasAnyEngines — `HasAnEngine` is VehicleModuleEngine's alone.
#[crate::probe::hit]
pub fn has_any_engines(world: &World, e: Entity) -> bool {
    attached(world, e).into_iter().any(|m| module_is(world, m, |p| p.is("VehicleModuleEngine")))
}

/// port: BaseVehicle.HasDriverMountPoints — its own and its attached modules' `isDriver` points.
#[crate::probe::hit]
pub fn has_driver_mount_points(world: &World, e: Entity) -> bool {
    let driver = |p: &crate::truth::prefabs::PrefabInfo| p.fields.vehicle.as_ref().is_some_and(|v| v.mount_points.iter().any(|m| m.is_driver));
    std::iter::once(e).chain(attached(world, e)).any(|m| module_is(world, m, driver))
}

/// port: ModularCar.IsComplete
#[crate::probe::hit]
pub fn is_complete(world: &World, e: Entity) -> bool {
    has_any_engines(world, e) && has_driver_mount_points(world, e) && !is_dead(world, e)
}

/// port: ModularCarCodeLock.CanHaveALock
#[crate::probe::hit]
pub fn can_have_a_lock(world: &World, e: Entity) -> bool {
    !is_dead(world, e) && has_driver_mount_points(world, e)
}

/// `inEditableLocation`, `immuneToDecay` =.
pub fn set_mode(world: &mut World, e: Entity, in_editable_location: bool, immune_to_decay: bool) {
    if let Some(mut en) = world.get_mut::<Engine>(e) {
        let c = &mut en.0.car;
        (c.in_editable_location, c.immune_to_decay) = (in_editable_location, immune_to_decay);
        // the record's own read, which no vanilla caller of the two fields makes
        let quiet = crate::probe::muted();
        let editable = is_editable_now(world, e);
        drop(quiet);
        record_editable(world, e, editable);
    }
}

/// `modularVehicle.editable` of the saved record.
/// TODO(exact): Save reads `IsEditableNow` itself; a mount or a death shows here at the next fixed step.
fn record_editable(world: &mut World, e: Entity, editable: bool) {
    if let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e) {
        r.0.modular_vehicle.get_or_insert_with(Box::default).editable = editable;
    }
}

pub fn immune_to_decay(world: &World, e: Entity) -> bool {
    car(world, e).is_some_and(|c| c.immune_to_decay)
}

/// port: BaseModularVehicle.get_IsEditableNow
#[crate::probe::hit]
pub fn is_editable_now(world: &mut World, e: Entity) -> bool {
    car(world, e).is_some_and(|c| c.in_editable_location) && could_be_edited(world, e)
}

/// BaseModularVehicle.VehicleFixedUpdate's own part: an update when `IsEditableNow` flips (`modularVehicle.editable`),
/// Reserved6 = `rigidBody.isKinematic`.
pub fn fixed_update(world: &mut World, e: Entity) {
    let editable = is_editable_now(world, e);
    let Some(prev) = car(world, e).map(|c| c.prev_editable) else { return };
    if editable != prev {
        record_editable(world, e, editable);
        world.entity_mut(e).insert(NetworkDirty);
        if let Some(mut en) = world.get_mut::<Engine>(e) {
            en.0.car.prev_editable = editable;
        }
    }
    let kinematic = is_kinematic(world, e);
    if flags::has(world, e, RESERVED6) != kinematic {
        flags::set(world, e, RESERVED6, kinematic);
    }
}
