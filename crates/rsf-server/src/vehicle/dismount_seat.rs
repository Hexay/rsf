//! The seat and its vehicle once a rider is off (`BaseMountable.DismountPlayer`'s end).

use bevy_ecs::prelude::*;

use super::mount::update_mount_flags;
use crate::entity::NetworkDirty;

/// `PlayerDismounted`'s overrides on the vehicle; a parachute's kills it and the seat.
pub(super) fn vehicle_dismounted(world: &mut World, player: Entity, seat: Entity) {
    if let Some(v) = super::base_vehicle::vehicle_parent(world, seat) {
        crate::deployable::games::arcade::player_dismounted(world, v, player);
        super::parachute_end::player_dismounted(world, v, player);
    }
}

pub(super) fn refresh_seat(world: &mut World, seat: Entity) {
    if world.get_entity(seat).is_ok() {
        update_mount_flags(world, seat);
    }
    // its flags may have killed it
    if let Ok(mut s) = world.get_entity_mut(seat) {
        s.insert(NetworkDirty);
    }
}
