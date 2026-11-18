//! A vehicle's seats (its child `BaseMountable`s) and who drives it.

pub mod swap;

use bevy_ecs::prelude::*;

use super::prefab;
use crate::entity::Networkable;
use crate::entity::net_cached::{net_cached, with_query};

/// port: BaseEntity.RPC_Server.FromMounted — the target is a mountable the player sits on (its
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

/// The vehicle's mount points (its seats), in net id order.
pub fn seats_of(world: &mut World, vehicle: Entity) -> Vec<Entity> {
    let mountables = net_cached(world, (), |world| {
        let mut v: Vec<(u64, Entity)> = world
            .query::<(Entity, &Networkable)>()
            .iter(world)
            .filter(|&(e, _)| prefab(world, e).is_some_and(|i| i.is("BaseMountable")))
            .map(|(e, n)| (n.id.0, e))
            .collect();
        v.sort_unstable();
        Mountables(v)
    });
    with_query::<crate::children::ParentParts, (), _>(world, |q, world| {
        let (q, index) = (q.query(world), world.get_resource::<crate::entity::NetIndex>());
        let parent = |e: Entity| q.get(e).ok().and_then(|p| crate::children::parent_from(index, p)).filter(|&p| p != e);
        mountables.0.iter().filter(|&&(_, e)| parent(e) == Some(vehicle)).map(|&(_, e)| e).collect()
    })
}

/// Every `BaseMountable` networkable, as (net id, entity) in order.
struct Mountables(Vec<(u64, Entity)>);

/// Whether `seat` is one of its vehicle's driver mount points (`MountPointInfo.isDriver`).
pub fn is_driver_seat(world: &World, vehicle: Entity, seat: Entity) -> bool {
    let (Some(v), Some(s)) = (prefab(world, vehicle), prefab(world, seat)) else {
        return false;
    };
    let path = s.path.to_lowercase();
    v.fields
        .vehicle
        .as_ref()
        .is_some_and(|f| f.mount_points.iter().any(|m| m.is_driver && m.prefab == path))
}

/// port: BaseVehicle.HasDriver — a player mounted on a driver seat.
#[crate::probe::hit]
pub fn has_driver(world: &mut World, vehicle: Entity) -> bool {
    let seats = seats_of(world, vehicle);
    seats.into_iter().any(|s| super::mount::mounted_on(world, s).is_some() && is_driver_seat(world, vehicle, s))
}

/// port: BaseVehicle.GetDriver — the player on the first occupied driver seat.
#[crate::probe::hit]
pub fn driver(world: &mut World, vehicle: Entity) -> Option<Entity> {
    let seats = seats_of(world, vehicle);
    seats.into_iter().filter(|&s| is_driver_seat(world, vehicle, s)).find_map(|s| super::mount::mounted_on(world, s))
}
