//! `BaseMountable.GetComfort` and its overrides, dispatched on the seat's most derived class.

use bevy_ecs::prelude::*;

fn is(world: &World, seat: Entity, class: &str) -> bool {
    super::prefab(world, seat).is_some_and(|p| p.is(class))
}

/// `seat.GetComfort()` (virtual).
pub fn get_comfort(world: &World, seat: Entity) -> f32 {
    if is(world, seat, "BaseChair") {
        base_chair_get_comfort(world, seat)
    } else if is(world, seat, "SlotMachine") {
        slot_machine_get_comfort(world, seat)
    } else if is(world, seat, "ModularCarSeat") {
        modular_car_seat_get_comfort(world, seat)
    } else {
        base_mountable_get_comfort(world, seat)
    }
}

/// port: BaseMountable.GetComfort
#[crate::probe::hit]
pub fn base_mountable_get_comfort(_world: &World, _seat: Entity) -> f32 {
    0.0
}

/// port: BaseChair.GetComfort
#[crate::probe::hit]
pub fn base_chair_get_comfort(_world: &World, _seat: Entity) -> f32 {
    1.0
}

/// port: SlotMachine.GetComfort
#[crate::probe::hit]
pub fn slot_machine_get_comfort(_world: &World, _seat: Entity) -> f32 {
    1.0
}

/// port: ModularCarSeat.GetComfort
#[crate::probe::hit]
pub fn modular_car_seat_get_comfort(world: &World, seat: Entity) -> f32 {
    super::prefab(world, seat).and_then(|p| p.fields.vehicle.as_ref()).map_or(0.0, |v| v.provides_comfort)
}
