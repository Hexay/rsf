//! `TrainCar.DecayTick`: a train car left alone for `traincar.decayminutes` dies (its health never drops).
//! A car our server doesn't move is in the train its saved coupling ids chain.

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;
use rsf_physics::Vec3;

use super::train_signal::TrackUser;
use crate::conn::convars;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::truth::trains::{Spline, TrainTracks};

/// `decayingFor`, `lastDecayTick` and `spawnOrigin` (`vehicle::Vehicle`).
#[derive(Debug, Clone, Copy, Default)]
pub struct TrainDecay {
    pub decaying_for: f32,
    pub last_tick: f32,
    pub spawn_origin: Vec3,
}

/// `completeTrain.trainCars`, `car` first.
fn complete_train(world: &World, car: Entity) -> Vec<Entity> {
    if super::train_move::simulated(world, car) {
        return super::train_sets::set_of(world, car).map(|s| s.cars.clone()).unwrap_or_default();
    }
    let mut train = vec![car];
    let mut i = 0;
    while let Some(&c) = train.get(i) {
        i += 1;
        let Some(b) = world.get::<Restored>(c).and_then(|r| r.0.base_train.as_deref()) else { continue };
        for id in [b.front_coupling_id.0, b.rear_coupling_id.0] {
            if let Some(&next) = world.resource::<NetIndex>().0.get(&NetId(id)).filter(|n| id != 0 && !train.contains(n)) {
                train.push(next);
            }
        }
    }
    train
}

fn is(world: &World, e: Entity, class: &str) -> bool {
    crate::vehicle::prefab(world, e).is_some_and(|i| i.is(class))
}

/// port: TrainCar.AnyPlayersOnTrainCar
#[crate::probe::hit]
fn any_players_on_train_car(world: &mut World, car: Entity) -> bool {
    crate::vehicle::base_vehicle::any_mounted(world, car) || crate::parent::contents::platform_has_player(world, car)
}

/// `CompleteTrain.AnyPlayersOnTrain` of `car`'s train.
pub(super) fn any_players_on_train(world: &mut World, car: Entity) -> bool {
    complete_train(world, car).into_iter().any(|c| any_players_on_train_car(world, c))
}

/// port: TrainCarUnloadable.IsEmpty — the saved `lootPercent`.
/// TODO(exact): `GetOrePercent` counts the storage; a fresh wagon's FillWithLoot and unloading are not ported (never empty).
#[crate::probe::hit]
fn is_empty(world: &World, car: Entity) -> bool {
    is(world, car, "TrainCarUnloadable") && world.get::<Restored>(car).and_then(|r| r.0.base_train.as_deref()).is_some_and(|b| b.loot_percent == 0.0)
}

pub(crate) fn front_track(world: &World, car: Entity) -> Option<&Spline> {
    world.get_resource::<TrainTracks>()?.splines.get(world.get::<TrackUser>(car)?.spline)
}

/// port: TrainCar.GetDecayMinutes
/// port: TrainCarUnloadable.GetDecayMinutes
#[crate::probe::hit]
fn get_decay_minutes(world: &World, car: Entity, has_passengers: bool) -> f32 {
    let (multiplier, unloads) = crate::vehicle::prefab(world, car)
        .and_then(|i| i.fields.vehicle.as_ref())
        .map_or((1.0, false), |v| (v.decay_time_multiplier, v.ore_or_fuel_wagon));
    if unloads && !has_passengers && is_empty(world, car) {
        return convars::float(world, "traincarunloadable.decayminutesafterunload", 10.0);
    }
    let at = crate::entity::bounds::position(world, car).unwrap_or_default();
    let (station, above_ground) = front_track(world, car).map_or((false, false), |s| (s.is_station, s.above_ground_spawn));
    let spawn_origin = world.get::<crate::vehicle::Vehicle>(car).map_or(Vec3::ZERO, |v| v.train_decay.spawn_origin);
    let near_origin = station && crate::math::unity::distance_v(spawn_origin, at) < 50.0;
    if has_passengers || crate::entity::close_connections::has_close_connections(world, at.into(), 30.0) || near_origin || above_ground {
        return f32::INFINITY;
    }
    convars::float(world, "traincar.decayminutes", 30.0) * multiplier
}

/// port: TrainCar.CanDieFromDecayNow
/// port: TrainCarUnloadable.CanDieFromDecayNow
#[crate::probe::hit]
fn can_die_from_decay_now(world: &World, car: Entity, train: &[Entity]) -> bool {
    is_empty(world, car) || is(world, car, "TrainEngine") || !train.iter().any(|&c| is(world, c, "TrainEngine"))
}

/// port: TrainCar.DecayTick
#[crate::probe::hit]
pub fn decay_tick(world: &mut World, car: Entity) {
    let train = complete_train(world, car);
    let occupied = crate::vehicle::seats::has_driver(world, car) || any_players_on_train(world, car);
    let now = crate::determinism::start::time(world);
    let Some(mut d) = world.get::<crate::vehicle::Vehicle>(car).map(|v| v.train_decay) else { return };
    if occupied {
        d.decaying_for = 0.0;
    }
    let limit = get_decay_minutes(world, car, occupied) * 60.0;
    let since = now - d.last_tick;
    d.last_tick = now;
    let counts = limit != f32::INFINITY;
    if counts {
        d.decaying_for += since;
    }
    if let Some(mut v) = world.get_mut::<crate::vehicle::Vehicle>(car) {
        v.train_decay = d;
    }
    if counts && d.decaying_for >= limit && can_die_from_decay_now(world, car, &train) {
        tracing::debug!(target: "rsf_server::vehicle", "train car {} decayed", world.get::<Networkable>(car).map_or(0, |n| n.id.0));
        crate::entity::kill::kill_mode(world, car, DestroyMode::GIB);
    }
}
