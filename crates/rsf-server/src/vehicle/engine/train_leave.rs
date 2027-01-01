//! A car leaves its `CompleteTrain`: for a new one it couples into, or as it dies.

use bevy_ecs::prelude::*;

use super::coaling_tower::Status;
use super::train_sets::{car, set_of};
use super::{train_couple, train_shunt};
use crate::truth::trains::TrainTracks;

/// port: TrainCar.RemoveFromCompleteTrain
#[crate::probe::hit]
pub(super) fn remove_from_complete_train(world: &mut World, e: Entity) {
    let Some(alone) = set_of(world, e).map(|s| s.cars == [e]) else { return };
    if alone {
        cleanup(world, e);
    } else {
        remove_train_car(world, e);
    }
}

/// port: CompleteTrain.Cleanup
#[crate::probe::port(ent = None)]
fn cleanup(world: &mut World, e: Entity) {
    train_shunt::end_shunting(world, e, Status::GenericError);
    let live = &mut world.resource_mut::<TrainTracks>().into_inner().live;
    if let Some(c) = live.cars.get(&e) {
        live.sets.remove(&c.set);
    }
}

/// port: CompleteTrain.RemoveTrainCar — the rest runs on, its speed turned round when its first car now faces the other way.
#[crate::probe::port(ent = None)]
fn remove_train_car(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    let live = &mut world.resource_mut::<TrainTracks>().into_inner().live;
    let Some(set) = live.cars.get(&e).and_then(|c| live.sets.get_mut(&c.set)) else { return };
    let Some(i) = set.cars.iter().position(|&c| c == e) else { return };
    // `coupledBackwards` of a car stays as it was when it joined
    let back = |c: Entity| live.cars.get(&c).is_some_and(|c| c.backwards);
    let was = back(set.cars[usize::from(i == 0)]);
    set.cars.remove(i);
    set.changed_at = now;
    set.lined_up = None;
    if back(set.cars[0]) != was {
        set.track_speed *= -1.0;
    }
}

/// `TrainCar.DoServerDestroy`: uncoupled at both ends, out of its train.
pub fn on_destroy(world: &mut World, e: Entity) {
    if car(world, e).is_none() {
        return;
    }
    train_couple::uncouple(world, e, true);
    train_couple::uncouple(world, e, false);
    remove_from_complete_train(world, e);
    let live = &mut world.resource_mut::<TrainTracks>().into_inner().live;
    live.cars.remove(&e);
    // it leaves every trigger as it dies
    for c in live.cars.values_mut() {
        c.contents.iter_mut().for_each(|c| c.trains.retain(|&t| t != e));
    }
}
