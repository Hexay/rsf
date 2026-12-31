//! The engine model's creation at `ServerInit` ([`server_init`]).

use bevy_ecs::prelude::*;
use rsf_vehicle::sub::Sub;
use rsf_vehicle::{Kind, Vehicle};

use super::tank::vanilla_time_zero;
use super::{Engine, boat, car, crane, heli_flares, kayak, storage, train, train_car};
use crate::base::flags;
use crate::entity::Networkable;
use crate::entity::saved::Restored;
use crate::truth::Prefabs;

/// `BaseSubmarine.Load`'s inputs and oxygen; the other vehicles' Loads read none.
fn loaded_sub(world: &World, e: Entity, new: Sub) -> Sub {
    match world.get::<Restored>(e).and_then(|r| r.0.submarine.as_deref()) {
        Some(s) => Sub {
            throttle: s.throttle.clamp(-1.0, 1.0),
            up_down: s.up_down.clamp(-1.0, 1.0),
            rudder: s.rudder.clamp(-1.0, 1.0),
            oxygen: s.oxygen.clamp(0.0, 1.0),
            ..new
        },
        None => new,
    }
}

/// port: GroundVehicle.InitShared's / PlayerHelicopter.InitShared's `VehicleEngineController` (Bike,
/// Snowmobile, ModularCar, minicopter and scrap heli: `Reserved4` starting) — the model, off; an
/// engine module's and an engine storage's own state. A helicopter's `lastEngineOnTime` is
/// `ServerInit`'s `realtimeSinceStartup` (`OnFlagsChanged` sets `Time.time`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    car::module_init(world, e);
    storage::server_init(world, e);
    heli_flares::server_init(world, e);
    let track = train_car::server_init(world, e);
    train::init_alt_color(world, e);
    let Some(net) = world.get::<Networkable>(e).cloned() else { return };
    let Some(info) = world.resource::<Prefabs>().get(net.prefab_id) else { return };
    #[cfg(feature = "physx")]
    if let Some(kind) = super::siege::kind(info) {
        return super::siege::server_init(world, e, net.id.0, kind);
    }
    let kind = if info.is("Bike") {
        Kind::Bike
    } else if info.is("Snowmobile") {
        Kind::Snowmobile
    } else if info.is("ModularCar") {
        Kind::ModularCar
    } else if info.is("PlayerHelicopterWithFlares") || info.is("AttackHelicopter") {
        Kind::Heli
    } else if info.is("RHIB") {
        Kind::Rhib
    } else if info.is("MotorRowboat") {
        Kind::Rowboat
    } else if info.is("HotAirBalloon") {
        Kind::Balloon
    } else if info.is("BaseSubmarine") {
        Kind::Submarine
    } else if info.is("TrainEngine") {
        Kind::Train
    } else if info.is("DiverPropulsionVehicle") {
        Kind::Dpv
    } else if info.is("BatteringRam") {
        Kind::Ram
    } else if info.is("MagnetCrane") {
        Kind::Crane
    } else if info.is("Kayak") {
        // Kayak.ServerInit: `timeSinceLastUsed = 0`
        let kayak = rsf_vehicle::kayak::Kayak { last_used: crate::determinism::start::time(world), ..Default::default() };
        world.entity_mut(e).insert(Engine(Vehicle { id: net.id.0, kind: Kind::Kayak, kayak, ..Default::default() }));
        return kayak::server_init(world, e);
    } else {
        return;
    };
    let attack = info.is("AttackHelicopter");
    let Some(f) = info.fields.vehicle.as_ref().and_then(|v| v.engine).filter(|f| f.fuel_powered || f.human.is_some()) else { return };
    if !kind.has_controller() {
        let tug = info.is("Tugboat");
        // MotorRowboat.ServerInit: `timeSinceLastUsedFuel = 0`
        let last_used_fuel = crate::determinism::start::time(world);
        let boat = rsf_vehicle::boat::Boat { fuel_per_sec: f.max_fuel_per_sec, last_had_driver: vanilla_time_zero(world), tug, last_used_fuel, ..Default::default() };
        let balloon = boat::balloon_loaded(world, e);
        world.entity_mut(e).insert(Engine(Vehicle { id: net.id.0, kind, boat, balloon, ..Default::default() }));
        return;
    }
    if kind == Kind::ModularCar {
        car::check_enable_central_locking(world, e);
    }
    if kind == Kind::Dpv {
        // port: DiverPropulsionVehicle.ServerInit's InvokeRandomized(DPVDecay, Random.Range(30, 60), …): the draw
        crate::rand::unpinned_range(world, "DiverPropulsionVehicle.ServerInit", 30.0, 60.0);
    }
    let starting_flag = if kind == Kind::Heli { flags::RESERVED4 } else { flags::RESERVED1 };
    let now = crate::determinism::start::time(world);
    let v = Vehicle {
        id: net.id.0,
        kind,
        engine: rsf_vehicle::engine::EngineDef { startup_time: f.startup_time, starting_flag, waterlogged_point: f.waterlogged_point },
        ride: rsf_vehicle::ride::Ride {
            idle_fuel_per_sec: f.idle_fuel_per_sec,
            max_fuel_per_sec: f.max_fuel_per_sec,
            has_bell: f.has_bell,
            sprint: f.human.map(|(_, time, regen)| (time, regen)),
            sprint_left: 1.0,
            ..Default::default()
        },
        fuel: rsf_vehicle::fuel::FuelSystem {
            human: f.human.map(|(percent_food, ..)| rsf_vehicle::human::Human { vehicle: net.id.0, percent_food }),
            ..Default::default()
        },
        // ModularCar.ServerInit: `lastEngineOnTime = realtimeSinceStartup`
        car: rsf_vehicle::car::Car { last_engine_on_time: crate::sim::real_time(world, now), ..Default::default() },
        heli: rsf_vehicle::heli::Heli {
            fuel_per_sec: f.max_fuel_per_sec,
            lift_dot_max: f.lift_dot_max,
            flares: !attack,
            last_engine_on_time: crate::sim::real_time(world, now),
            last_push: 0.0,
            attack: attack.then(|| {
                let zero = vanilla_time_zero(world);
                rsf_vehicle::attack_heli::Attack { failed_weapon_rpc: zero, failed_flare_rpc: zero, last_gunner_input: zero }
            }),
            ..Default::default()
        },
        sub: rsf_vehicle::sub::Sub {
            reload_time: f.reload_time,
            torpedo_fired: vanilla_time_zero(world),
            fail_rpc: vanilla_time_zero(world),
            // DiverPropulsionVehicle.ServerInit: `timeSinceLastUsed = 0`
            last_used: if kind == Kind::Dpv { now } else { now - f.auto_surface },
            ..loaded_sub(world, e, rsf_vehicle::sub::Sub::new(now, f.idle_fuel_per_sec, f.max_fuel_per_sec, f.auto_surface))
        },
        train: train::model(world, e, &f),
        terrain: rsf_vehicle::terrain::Terrain::new(vanilla_time_zero(world), f.bad_terrain_drag),
        crane: if kind == Kind::Crane { crane::model(world, e, f.idle_fuel_per_sec, f.max_fuel_per_sec) } else { Default::default() },
        ..Default::default()
    };
    world.entity_mut(e).insert(Engine(v));
    if let Some(track) = track {
        super::train_move::put(world, e, track);
    }
    if kind == Kind::ModularCar || (matches!(kind, Kind::Bike | Kind::Crane | Kind::Ram) && world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.physx)) {
        crate::vehicle::car_body_live::create(world, e);
    }
    #[cfg(feature = "physx")]
    if world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.physx && c.physx_rides)
        && (kind == Kind::Snowmobile || (kind == Kind::Heli && crate::vehicle::heli_px::has_wheels(world, e)))
    {
        crate::vehicle::car_body_live::create(world, e);
    }
}
