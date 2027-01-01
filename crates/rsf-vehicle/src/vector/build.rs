//! A vector's `pre` nodes → the crate's model: vehicles (car modules and engine parts, single-rider
//! fields), fuel systems, tanks.

use rsf_vectors::{Node, Snap};
use serde_json::Value;

use crate::car::{Car, Module, SeatInputs};
use crate::engine::{EngineDef, EngineState};
use crate::fuel::FuelSystem;
use crate::module_engine::{EngineModule, EngineParts};
use crate::ride::Ride;
use crate::{Kind, Vehicle};

pub fn f32_of(n: &Node, k: &str) -> Option<f32> {
    n.v.get(k).and_then(rsf_vectors::format::f32_of)
}

pub fn i64_of(n: &Node, k: &str) -> Option<i64> {
    n.v.get(k).and_then(Value::as_i64)
}

pub fn bool_of(n: &Node, k: &str) -> Option<bool> {
    n.v.get(k).and_then(Value::as_bool)
}

fn ids(n: &Node, k: &str) -> Vec<u64> {
    n.v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default()
}

fn list<T>(n: &Node, k: &str, f: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    n.v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(f).collect()).unwrap_or_default()
}

pub fn kind_of(ty: &str) -> Option<Kind> {
    match ty {
        "ModularCar" => Some(Kind::ModularCar),
        "Bike" => Some(Kind::Bike),
        "Snowmobile" => Some(Kind::Snowmobile),
        "Minicopter" | "ScrapTransportHelicopter" => Some(Kind::Heli),
        "MotorRowboat" => Some(Kind::Rowboat),
        "RHIB" => Some(Kind::Rhib),
        "BaseSubmarine" | "SubmarineDuo" => Some(Kind::Submarine),
        "TrainEngine" => Some(Kind::Train),
        "DiverPropulsionVehicle" => Some(Kind::Dpv),
        "RidableHorse" => Some(Kind::Horse),
        _ => None,
    }
}

/// The player's seat hangs under vehicle `ent` (its parent chain).
pub fn seat_of_vehicle(v: &rsf_vectors::Vector, player: u64, ent: u64) -> bool {
    let mut id = v.pre.node(player).and_then(|p| i64_of(p, "mounted.uid")).unwrap_or(0) as u64;
    for _ in 0..4 {
        if id == ent {
            return true;
        }
        id = match v.pre.node(id).and_then(|n| i64_of(n, "parentEntity.uid")) {
            Some(p) if p != 0 => p as u64,
            _ => return false,
        };
    }
    false
}

/// A boat's `EntityFuelSystem` field prefix (others': `engineController.FuelSystem.`).
pub const BOAT_FUEL: &str = "fuelSystem.";

/// An `EntityFuelSystem`'s fields under `prefix` (`engineController.FuelSystem.` on its owner, ``
/// on the system itself).
pub fn fuel_of(n: &Node, prefix: &str) -> Result<FuelSystem, String> {
    let k = |s: &str| format!("{prefix}{s}");
    Ok(FuelSystem {
        tank: i64_of(n, &k("fuelStorageInstance.uid")).filter(|&t| t != 0).map(|t| t as u64),
        pending_fuel: f32_of(n, &k("pendingFuel")).ok_or("pendingFuel not recorded")?,
        next_fuel_check_time: f32_of(n, &k("nextFuelCheckTime")).ok_or("nextFuelCheckTime not recorded")?,
        cached_has_fuel: bool_of(n, &k("cachedHasFuel")).ok_or("cachedHasFuel not recorded")?,
        human: None,
    })
}

pub fn engine_module(n: &Node) -> Option<EngineModule> {
    Some(EngineModule {
        id: n.id?,
        kw: i64_of(n, "engine.engineKW")? as i32,
        idle_fuel_per_sec: f32_of(n, "engine.idleFuelPerSec")?,
        max_fuel_per_sec: f32_of(n, "engine.maxFuelPerSec")?,
        health_fraction: f32_of(n, "healthFraction")?,
        is_usable: bool_of(n, "IsUsable")?,
        perf_acceleration: f32_of(n, "PerformanceFractionAcceleration")?,
        perf_top_speed: f32_of(n, "PerformanceFractionTopSpeed")?,
        perf_fuel_economy: f32_of(n, "PerformanceFractionFuelEconomy")?,
        perf_overall: f32_of(n, "OverallPerformanceFraction")?,
    })
}

/// An engine module's performance fields as the probe records them.
pub fn module_fields(e: &EngineModule) -> serde_json::Map<String, Value> {
    let f = rsf_vectors::format::f32_val;
    let mut m = serde_json::Map::new();
    m.insert("IsUsable".into(), Value::Bool(e.is_usable));
    m.insert("PerformanceFractionAcceleration".into(), f(e.perf_acceleration));
    m.insert("PerformanceFractionTopSpeed".into(), f(e.perf_top_speed));
    m.insert("PerformanceFractionFuelEconomy".into(), f(e.perf_fuel_economy));
    m.insert("OverallPerformanceFraction".into(), f(e.perf_overall));
    m
}

fn parts(n: &Node) -> Option<EngineParts> {
    Some(EngineParts {
        is_usable: bool_of(n, "isUsable")?,
        acceleration_boost: f32_of(n, "accelerationBoostPercent")?,
        top_speed_boost: f32_of(n, "topSpeedBoostPercent")?,
        fuel_economy_boost: f32_of(n, "fuelEconomyBoostPercent")?,
    })
}

/// The car's attached modules: its children of a `BaseVehicleModule` type, in child order.
fn modules(snap: &Snap, car: &Node) -> Result<Vec<Module>, String> {
    let mut out = Vec::new();
    for id in ids(car, "children") {
        let Some(m) = snap.node(id) else { continue };
        if !m.ty.starts_with("VehicleModule") {
            continue;
        }
        let engine = if m.ty == "VehicleModuleEngine" { Some(engine_module(m).ok_or("engine module fields")?) } else { None };
        let parts = ids(m, "children").into_iter().filter_map(|c| snap.node(c)).find(|c| c.ty == "EngineStorage").and_then(parts);
        out.push(Module { id, engine, parts });
    }
    Ok(out)
}

fn seats(n: &Node) -> Vec<(u64, SeatInputs)> {
    let keys = ids(n, "driverSeatInputs.Keys.*");
    let fl = |k: &str| list(n, k, rsf_vectors::format::f32_of);
    let bl = |k: &str| list(n, k, Value::as_bool);
    let (steer, throttle, brake) = (fl("driverSeatInputs.Values.*.steerInput"), fl("driverSeatInputs.Values.*.throttleInput"), fl("driverSeatInputs.Values.*.brakeInput"));
    let (smod, hb) = (bl("driverSeatInputs.Values.*.steerMod"), bl("driverSeatInputs.Values.*.handbrakeInput"));
    keys.iter()
        .enumerate()
        .map(|(i, &s)| {
            let g = |v: &Vec<f32>| v.get(i).copied().unwrap_or(0.0);
            let b = |v: &Vec<bool>| v.get(i).copied().unwrap_or(false);
            (s, SeatInputs { steer: g(&steer), steer_mod: b(&smod), brake: g(&brake), throttle: g(&throttle), handbrake: b(&hb) })
        })
        .collect()
}

fn engine_state(i: i64) -> EngineState {
    match i {
        1 => EngineState::Starting,
        2 => EngineState::On,
        _ => EngineState::Off,
    }
}

/// A vehicle node (`ModularCar`, `Bike`, `Snowmobile`) of `snap`.
pub fn vehicle_of(snap: &Snap, n: &Node) -> Result<Vehicle, String> {
    let kind = kind_of(&n.ty).ok_or_else(|| format!("{} is not a ported vehicle", n.ty))?;
    if matches!(kind, Kind::Rowboat | Kind::Rhib) {
        return Ok(Vehicle {
            id: n.id.ok_or("vehicle node id")?,
            kind,
            flags: i64_of(n, "flags").unwrap_or(0) as i32,
            dead: i64_of(n, "lifestate").unwrap_or(0) != 0,
            fuel: fuel_of(n, BOAT_FUEL)?,
            boat: super::boat::boat_of(n)?,
            ..Default::default()
        });
    }
    if kind == Kind::Horse {
        let (id, flags) = (n.id.ok_or("vehicle node id")?, i64_of(n, "flags").unwrap_or(0) as i32);
        return Ok(Vehicle { id, kind, flags, horse: super::horse::horse_of(n)?, ..Default::default() });
    }
    let mut v = Vehicle {
        id: n.id.ok_or("vehicle node id")?,
        kind,
        flags: i64_of(n, "flags").unwrap_or(0) as i32,
        dead: i64_of(n, "lifestate").unwrap_or(0) != 0,
        fuel: match super::dpv::human_fuel(n) {
            Some(f) => f,
            None => fuel_of(n, "engineController.FuelSystem.")?,
        },
        engine: EngineDef {
            startup_time: f32_of(n, "engineController.engineStartupTime").ok_or("engineStartupTime")?,
            starting_flag: i64_of(n, "engineController.engineStartingFlag").ok_or("engineStartingFlag")? as i32,
            waterlogged_point: n.v.get("engineController.waterloggedPoint.position").is_some_and(|p| !p.is_null()),
        },
        ..Default::default()
    };
    match kind {
        Kind::ModularCar => {
            v.car = Car {
                seats: seats(n),
                modules: modules(snap, n)?,
                last_engine_on_time: f32_of(n, "lastEngineOnTime").ok_or("lastEngineOnTime")?,
                last_set_engine_state: engine_state(i64_of(n, "lastSetEngineState").ok_or("lastSetEngineState")?),
                ..Default::default()
            };
        }
        Kind::Heli => v.heli = heli(n)?,
        Kind::Submarine => v.sub = super::sub::sub_of(n)?,
        Kind::Train => v.train = super::train::train_of(n)?,
        Kind::Dpv => v.sub = super::dpv::dpv_of(n)?,
        _ => {
            v.ride = Ride {
                steer: f32_of(n, "_steer").ok_or("_steer")?,
                throttle: f32_of(n, "_throttle").ok_or("_throttle")?,
                brake: f32_of(n, "_brake").ok_or("_brake")?,
                last_used: f32_of(n, "timeSinceLastUsed").unwrap_or(0.0),
                idle_fuel_per_sec: f32_of(n, "idleFuelPerSec").ok_or("idleFuelPerSec")?,
                max_fuel_per_sec: f32_of(n, "maxFuelPerSec").ok_or("maxFuelPerSec")?,
                has_bell: bool_of(n, "hasBell").unwrap_or(false),
                bell_ding: f32_of(n, "timeSinceBellDing").unwrap_or(0.0),
                hop: crate::hop::Hop { has: bool_of(n, "hasBunnyhop").unwrap_or(false), last: f32_of(n, "timeSinceLastBunnyhop").unwrap_or(0.0) },
                ..Default::default()
            };
            super::dpv::human_bike(n, &mut v)?;
        }
    }
    Ok(v)
}

pub const HELI_INPUT: [&str; 4] = ["currentInputState.throttle", "currentInputState.roll", "currentInputState.yaw", "currentInputState.pitch"];
pub const HELI_CACHED: [&str; 3] = ["cachedRoll", "cachedYaw", "cachedPitch"];

fn heli(n: &Node) -> Result<crate::heli::Heli, String> {
    let f = |k: &str| f32_of(n, k).ok_or_else(|| format!("{k} not recorded"));
    Ok(crate::heli::Heli {
        throttle: f(HELI_INPUT[0])?,
        roll: f(HELI_INPUT[1])?,
        yaw: f(HELI_INPUT[2])?,
        pitch: f(HELI_INPUT[3])?,
        ground_control: bool_of(n, "currentInputState.groundControl").ok_or("groundControl")?,
        cached: [f(HELI_CACHED[0])?, f(HELI_CACHED[1])?, f(HELI_CACHED[2])?],
        last_player_input_time: f("lastPlayerInputTime")?,
        last_engine_on_time: f("lastEngineOnTime")?,
        auto_hover: bool_of(n, "autoHover").ok_or("autoHover")?,
        fuel_per_sec: f("fuelPerSec")?,
        flares: true,
        failed_flare_rpc: f32_of(n, "timeSinceFailedFlareRPC").unwrap_or(0.0),
        cache_grounded: bool_of(n, "cacheGrounded").unwrap_or(false),
        last_push: f("timeSinceLastPush")?,
        wheels_asleep: false,
        wheels_off_last_step: false,
        attack: None,
        lift_dot_max: f32_of(n, "liftDotMax").unwrap_or(0.75),
        body: Default::default(),
        flight: Default::default(),
        impact: Default::default(),
    })
}

pub fn heli_fields(v: &Vehicle) -> Vec<(&'static str, Value)> {
    let h = &v.heli;
    let f = rsf_vectors::format::f32_val;
    let mut out: Vec<(&'static str, Value)> = HELI_INPUT.iter().zip([h.throttle, h.roll, h.yaw, h.pitch]).map(|(k, x)| (*k, f(x))).collect();
    out.extend(HELI_CACHED.iter().zip(h.cached).map(|(k, x)| (*k, f(x))));
    out.push(("currentInputState.groundControl", Value::Bool(h.ground_control)));
    out.push(("lastPlayerInputTime", f(h.last_player_input_time)));
    out.push(("lastEngineOnTime", f(h.last_engine_on_time)));
    out.push(("timeSinceFailedFlareRPC", f(h.failed_flare_rpc)));
    out.push(("cacheGrounded", Value::Bool(h.cache_grounded)));
    out
}

pub fn seat_inputs_fields(v: &Vehicle) -> Vec<(&'static str, Value)> {
    let f = |g: fn(&SeatInputs) -> f32| Value::Array(v.car.seats.iter().map(|(_, s)| rsf_vectors::format::f32_val(g(s))).collect());
    let b = |g: fn(&SeatInputs) -> bool| Value::Array(v.car.seats.iter().map(|(_, s)| Value::Bool(g(s))).collect());
    vec![
        ("driverSeatInputs.Keys.*", Value::Array(v.car.seats.iter().map(|(k, _)| Value::from(*k)).collect())),
        ("driverSeatInputs.Values.*.steerInput", f(|s| s.steer)),
        ("driverSeatInputs.Values.*.throttleInput", f(|s| s.throttle)),
        ("driverSeatInputs.Values.*.brakeInput", f(|s| s.brake)),
        ("driverSeatInputs.Values.*.steerMod", b(|s| s.steer_mod)),
        ("driverSeatInputs.Values.*.handbrakeInput", b(|s| s.handbrake)),
    ]
}
