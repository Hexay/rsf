//! `ModularCarCodeLock` over a loaded car's record: `lockCode` from its disk part, `whitelistUsers`
//! from the networked one. A spawned car has no lock (`TryAddALock` is not ported).

use bevy_ecs::prelude::*;

use crate::base::flags;
use crate::entity::player::{Player, life};
use crate::entity::saved::Restored;
use crate::persist::disk::DiskOnly;

/// port: ModularCarCodeLock.PlayerCanUseThis — a door with central locking off is free.
#[crate::probe::hit]
pub fn player_can_use(world: &World, car: Entity, player: Entity, door: bool) -> bool {
    if door && !flags::has(world, car, flags::RESERVED2) {
        return true;
    }
    has_lock_permission(world, car, player)
}

/// A `ModularCarSeat`'s `associatedSeatingModule` (its parent) and that module's `DoorsAreLockable`.
fn seating_module(world: &World, seat: Entity) -> Option<(Entity, bool)> {
    if !crate::vehicle::prefab(world, seat).is_some_and(|i| i.is("ModularCarSeat")) {
        return None;
    }
    let module = crate::children::parent_of(world, seat)?;
    let lockable = crate::vehicle::prefab(world, module).and_then(|i| i.fields.base.modular.as_ref()).is_some_and(|m| m.doors_lockable);
    Some((module, lockable))
}

/// port: ModularCarSeat.CanSwapToThis — a lockable seating module on a `ModularCar` asks the car
/// (`PlayerCanUseThis`, Door); any other mountable allows.
#[crate::probe::hit]
pub fn can_swap_to(world: &World, seat: Entity, player: Entity) -> bool {
    let Some((module, true)) = seating_module(world, seat) else { return true };
    match crate::children::parent_of(world, module).filter(|&c| crate::vehicle::prefab(world, c).is_some_and(|i| i.is("ModularCar"))) {
        Some(car) => player_can_use(world, car, player, true),
        None => true,
    }
}

/// port: ModularCar.MountEligable's own part — the ideal seat's module not lockable, else
/// `PlayerCanUseThis` (Door). `BaseVehicle.MountEligable`'s owner rule is not ported.
#[crate::probe::hit]
pub fn mount_eligible(world: &World, car: Entity, ideal: Option<Entity>, player: Entity) -> bool {
    ideal.and_then(|s| seating_module(world, s)).is_some_and(|(_, lockable)| !lockable) || player_can_use(world, car, player, true)
}

/// port: ModularCarCodeLock.HasLockPermission(BasePlayer) — alive, then no lock or whitelisted.
#[crate::probe::hit]
fn has_lock_permission(world: &World, car: Entity, player: Entity) -> bool {
    let Some(p) = world.get::<Player>(player).filter(|p| p.lifestate != life::DEAD) else { return false };
    let code = world.get::<DiskOnly>(car).and_then(|d| d.0.modular_car.as_deref()).and_then(|m| m.lock_code.as_deref());
    if code.is_none_or(str::is_empty) {
        return true;
    }
    world.get::<Restored>(car).and_then(|r| r.0.modular_car.as_deref()).is_some_and(|m| m.whitelist_users.contains(&p.userid))
}
