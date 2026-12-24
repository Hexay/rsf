//! The lift's two triggers: `playerTrigger`'s contents and the `VehicleLiftOccupantTrigger` with its `carOccupant`.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Volume};

use super::{CarLift, PLAYER_TRIGGER, lifts, platform};
use crate::deployable::ctx;
use crate::entity::trigger_port::prefab_trigger;
use crate::entity::{NetId, networkable_port};
use crate::physics::Physics;

fn player_zone_occupied(world: &World, e: Entity) -> bool {
    let Some((volume, layers)) = prefab_trigger(world, e, PLAYER_TRIGGER) else { return false };
    let mut hits = Vec::new();
    world.resource::<Physics>().world.trigger_overlap(&volume, &QueryFilter::mask(layers), &mut hits);
    !hits.is_empty()
}

/// The modular cars whose own colliders are in the occupant zone.
fn cars_in_zone(world: &World, e: Entity) -> Vec<Entity> {
    let Some((zone, layers)) = platform::occupant_zone(world, e) else { return Vec::new() };
    let mut ids = world.resource::<Physics>().world.overlap_owners(&Volume::Box(zone), &QueryFilter::mask(layers));
    ids.sort_unstable();
    ids.into_iter().filter_map(|id| networkable_port::find(world, NetId(id))).filter(|&c| ctx::is(world, c, "ModularCar")).collect()
}

/// port: VehicleLiftOccupantTrigger.OnEntityEnter
#[crate::probe::hit]
fn on_entity_enter(world: &mut World, lift: Entity, ent: Entity) {
    let Some(mut l) = world.get_mut::<CarLift>(lift) else { return };
    if !l.in_zone.contains(&ent) {
        l.in_zone.push(ent);
    }
    l.trigger_car.get_or_insert(ent);
}

/// port: VehicleLiftOccupantTrigger.OnEntityLeave
#[crate::probe::hit]
fn on_entity_leave(world: &mut World, lift: Entity, ent: Entity) {
    let Some(mut l) = world.get_mut::<CarLift>(lift) else { return };
    l.in_zone.retain(|&c| c != ent);
    if l.trigger_car == Some(ent) {
        l.trigger_car = l.in_zone.first().copied();
    }
}

/// `BaseEntity.RemoveFromTriggers` of a killed car: it leaves the lifts' triggers.
pub fn on_car_killed(world: &mut World, car: Entity) {
    if !ctx::is(world, car, "ModularCar") {
        return;
    }
    for e in lifts(world) {
        if world.get::<CarLift>(e).is_some_and(|l| l.in_zone.contains(&car)) {
            on_entity_leave(world, e, car);
        }
    }
}

/// The lifts' triggers after a frame's physics.
/// TODO(exact): once per frame, also when it held several steps.
pub fn frame(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    for e in lifts(world) {
        let player_inside = player_zone_occupied(world, e);
        let inside = cars_in_zone(world, e);
        let Some(mut l) = world.get_mut::<CarLift>(e) else { continue };
        l.player_inside = player_inside;
        l.awaits_zone = false;
        let before = l.in_zone.clone();
        for &gone in before.iter().filter(|c| !inside.contains(c)) {
            on_entity_leave(world, e, gone);
        }
        for &new in inside.iter().filter(|c| !before.contains(c)) {
            on_entity_enter(world, e, new);
        }
    }
}
