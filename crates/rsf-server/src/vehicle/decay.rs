//! The vehicles' decay invokes on `InvokeHandler`: each class's gate, then its damage
//! (`clocks::decay`, which runs a replay's recorded decays past the same gates: a pinned world has
//! no handler, so nothing decays twice). The kayak's is `engine::kayak`, the rowboat's `engine::boat_decay`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_vehicle::Vehicle as Model;

use super::engine::{Engine, boat_decay, horse, train_car, train_decay};
use crate::base::flags;
use crate::clocks::decay::{BOAT_DECAY_TICK, balloon_minutes, bike_minutes, boat_minutes, car_decay, heli_minutes, self_decay, water_vehicle_decay};
use crate::combat::health_port::{health_fraction, is_dead};
use crate::conn::convars;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::invoke_lockstep::on_handler;
use crate::persist::load::SavedRecord;
use crate::privilege::outside::is_outside;

pub const CAR: &str = "ModularCar.DecayTick";
pub const BIKE: &str = "Bike.BikeDecay";
pub const HELI: &str = "PlayerHelicopter.DecayTick";
pub const BALLOON: &str = "HotAirBalloon.DecayTick";
pub const SUB: &str = "BaseSubmarine.SubmarineDecay";
pub const DPV: &str = "DiverPropulsionVehicle.DPVDecay";
pub const PLAYER_BOAT: &str = "PlayerBoat.BoatDecay";

pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    match method {
        CAR => modular_car(world, e),
        BIKE => bike(world, e),
        HELI => heli(world, e),
        BALLOON => balloon(world, e),
        SUB => submarine(world, e),
        DPV => scooter(world, e),
        PLAYER_BOAT => player_boat(world, e),
        horse::DECAY => ridden_horse(world, e),
        super::horse_hitch::EAT => super::horse_hitch::eat_from_hitch(world, e),
        boat_decay::DECAY => boat_decay::boat_decay(world, e),
        train_car::DECAY_TICK => train_decay::decay_tick(world, e),
        _ => return false,
    }
    true
}

/// `ServerInit`'s `InvokeRandomized(method, Random.Range(30, 60), 60, 6)` of a vehicle spawned on a running
/// server, drawn at `site`; a loaded one's is `determinism::start_list`'s row.
/// Gotcha: a fresh spawn has a `Restored` too (its network template): only `SavedRecord` tells it is loaded.
pub fn schedule_decay(world: &mut World, e: Entity, method: &'static str, site: &str) {
    if world.get::<SavedRecord>(e).is_some() {
        return;
    }
    let first = crate::rand::unpinned_range(world, site, 30.0, 60.0);
    if on_handler(world) {
        invoke_randomized(world, e, method, first, 60.0, 6.0);
    }
}

fn model<T>(world: &World, e: Entity, f: impl FnOnce(&Model) -> T) -> Option<T> {
    world.get::<Engine>(e).map(|en| f(&en.0))
}

/// port: ModularCar.DecayTick
#[crate::probe::hit]
fn modular_car(world: &mut World, e: Entity) {
    let Some(last_on) = model(world, e, |v| v.car.last_engine_on_time) else { return };
    if flags::has(world, e, flags::ON) || crate::vehicle::modular_car::lift_hold::immune_to_decay(world, e) || crate::determinism::start::time(world) < last_on + 600.0 {
        return;
    }
    if is_dead(world, e) {
        let modules = crate::vehicle::attached_modules::attached(world, e);
        let num = 1.0 / (5.0 * modules.len().max(1) as f32);
        return super::engine::car::do_decay_damage(world, e, &modules, 600.0 * num);
    }
    let outside = is_outside(world, e);
    car_decay(world, e, outside);
}

/// port: Bike.BikeDecay
#[crate::probe::hit]
fn bike(world: &mut World, e: Entity) {
    let Some(last_used) = model(world, e, |v| v.ride.last_used) else { return };
    if is_dead(world, e) || crate::determinism::start::time(world) - last_used < 2700.0 {
        return;
    }
    if is_outside(world, e) {
        self_decay(world, e, 1.0 / bike_minutes(world));
    }
}

/// port: PlayerHelicopter.DecayTick
#[crate::probe::hit]
fn heli(world: &mut World, e: Entity) {
    let Some(last_on) = model(world, e, |v| v.heli.last_engine_on_time) else { return };
    if health_fraction(world, e) == 0.0 || flags::has(world, e, flags::ON) || crate::determinism::start::time(world) < last_on + 600.0 {
        return;
    }
    let outside = is_outside(world, e);
    self_decay(world, e, 1.0 / heli_minutes(world, outside));
}

/// port: HotAirBalloon.DecayTick — a full one that moved 2 m since the last tick is spared.
#[crate::probe::hit]
fn balloon(world: &mut World, e: Entity) {
    let Some(b) = model(world, e, |v| v.balloon) else { return };
    if health_fraction(world, e) == 0.0 {
        return;
    }
    let inflated = b.fully_inflated();
    if inflated {
        let at = crate::entity::bounds::position(world, e).unwrap_or_default();
        let last = v3(b.last_failed_decay[0], b.last_failed_decay[1], b.last_failed_decay[2]);
        let stuck = last != Vec3::ZERO && crate::math::unity::distance_v(last, at) < 2.0;
        if let Some(mut en) = world.get_mut::<Engine>(e) {
            en.0.balloon.last_failed_decay = [at.x, at.y, at.z];
        }
        if !stuck {
            return;
        }
        let _sphere = crate::rand::on_unit_sphere(world, BALLOON);
        #[cfg(feature = "physx")]
        crate::item_physics::physx::balloon::decay_push(world, e, _sphere);
    }
    if crate::determinism::start::time(world) - b.last_blast >= 600.0 && (inflated || is_outside(world, e)) {
        self_decay(world, e, 1.0 / balloon_minutes(world));
    }
}


/// port: BaseSubmarine.SubmarineDecay — the rowboat's start delay.
#[crate::probe::hit]
fn submarine(world: &mut World, e: Entity) {
    under_water(world, e);
}

/// port: DiverPropulsionVehicle.DPVDecay() — by the submarines' convars.
#[crate::probe::hit]
fn scooter(world: &mut World, e: Entity) {
    under_water(world, e);
}

fn under_water(world: &mut World, e: Entity) {
    let Some(last_used) = model(world, e, |v| v.sub.last_used) else { return };
    let since = crate::determinism::start::time(world) - last_used;
    let m = boat_minutes(world, "basesubmarine");
    let delay = boat_minutes(world, "motorrowboat").start_delay;
    water_vehicle_decay(world, e, BOAT_DECAY_TICK, since, m.outside, m.deep, delay, true);
}

/// port: PlayerBoat.BoatDecay — `timeSinceLastUsed` as saved, counted on from the load.
/// TODO(exact): `ResetTimeSinceUsed` by a turned `SteeringWheel` (not ported: nothing steers one).
#[crate::probe::hit]
fn player_boat(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    let Some(since) = super::player_boat::time_since_last_used(world, e, now) else { return };
    let minutes = convars::float(world, "playerboat.decayminutes", 720.0);
    let delay = convars::float(world, "playerboat.decaystartdelayminutes", 1440.0);
    let indoors = boat_decay::prevent_decay_indoors(world, e);
    water_vehicle_decay(world, e, BOAT_DECAY_TICK, since, minutes, minutes, delay, indoors);
}

/// port: RidableHorse.HorseDecay
#[crate::probe::hit]
fn ridden_horse(world: &mut World, e: Entity) {
    let Some(ridden) = model(world, e, |v| v.horse.last_ridden) else { return };
    let (eaten, next) = world.get::<super::Vehicle>(e).map_or((f32::NEG_INFINITY, 0.0), |v| (v.hitch.last_eat, v.hitch.next_decay));
    let for_sale = crate::emit::live::getters::horse_is_for_sale(world, e);
    let now = crate::determinism::start::time(world);
    if health_fraction(world, e) == 0.0 || now < ridden + 600.0 || now < eaten + 600.0 || for_sale || now < next {
        return;
    }
    let scale = if is_outside(world, e) { 0.5 } else { 1.0 };
    let minutes = convars::float(world, "ridablehorse.decayminutes", 180.0);
    self_decay(world, e, 1.0 / minutes * scale);
}
