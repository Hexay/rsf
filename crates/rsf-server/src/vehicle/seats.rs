//! A vehicle's seats (its child `BaseMountable`s) and who drives it.

pub mod swap;

use bevy_ecs::prelude::*;

use super::prefab;

/// port: BaseEntity.RPC_Server.FromMounted.Test — the target is a mountable the player sits on (its
/// own rider: a vehicle with child seats has none, the Ballista's is its driver), or the target's
/// parent is.
#[crate::probe::hit]
pub fn from_mounted(world: &mut World, target: Entity, player: Entity) -> bool {
    let mountable = |world: &World, e: Entity| prefab(world, e).is_some_and(|i| i.is("BaseMountable"));
    let seat = if mountable(world, target) { Some(target) } else { super::parent_of(world, target).filter(|&p| mountable(world, p)) };
    let Some(seat) = seat else { return false };
    if prefab(world, seat).is_some_and(|i| i.is("Ballista")) {
        return super::loot::driver_of(world, seat) == Some(player);
    }
    super::mount::mounted_on(world, seat) == Some(player)
}

/// The vehicle's mount points (its seats), in net id order; a boat's wheel is mounted by itself, no mount point.
pub fn seats_of(world: &mut World, vehicle: Entity) -> Vec<Entity> {
    let mut seats = crate::children::parented_children(world, vehicle);
    seats.retain(|&e| e != vehicle && prefab(world, e).is_some_and(|i| i.is("BaseMountable") && !i.is("SteeringWheel")));
    seats
}

/// Whether `seat` is one of its vehicle's driver mount points (`MountPointInfo.isDriver`).
pub fn is_driver_seat(world: &World, vehicle: Entity, seat: Entity) -> bool {
    let (Some(v), Some(s)) = (prefab(world, vehicle), prefab(world, seat)) else {
        return false;
    };
    let points = v.fields.vehicle.as_ref().map_or(&[][..], |f| &f.mount_points);
    let of_prefab = |driver: bool| points.iter().any(|m| m.is_driver == driver && is_lowercase_of(&m.prefab, &s.path));
    if !(of_prefab(true) && of_prefab(false)) {
        return of_prefab(true);
    }
    // one seat prefab at every point (BlackjackMachine, the sedan rail car): only the middle or left one drives
    let index = super::conditionals::camper::mountables(world, vehicle).into_iter().find(|&(_, e)| e == seat).map(|(i, _)| i);
    index.and_then(|i| points.get(usize::try_from(i).ok()?)).is_some_and(|m| m.is_driver)
}

/// `lower == path.to_lowercase()`, without allocating for an ASCII path.
fn is_lowercase_of(lower: &str, path: &str) -> bool {
    if !path.is_ascii() {
        return lower == path.to_lowercase();
    }
    lower.len() == path.len() && lower.bytes().zip(path.bytes()).all(|(l, p)| l == p.to_ascii_lowercase())
}

/// port: BaseVehicle.HasDriver — a player mounted on a driver seat.
#[crate::probe::hit]
pub fn has_driver(world: &mut World, vehicle: Entity) -> bool {
    let seats = seats_of(world, vehicle);
    seats.into_iter().any(|s| super::mount::mounted_on(world, s).is_some() && is_driver_seat(world, vehicle, s))
}
