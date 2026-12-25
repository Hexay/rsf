//! The `vehicles` group's hand field entries: out/emit/fields/vehicles/ (research/emit/FIELDS.md).
//! Most read the engine model ([`Engine`]), guarded to the field's class by its [`Kind`].
// the `/// field:` markers sit on macro invocations (FIELDS.md § Entry)
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};
use rsf_vehicle::car::SeatInputs;
use rsf_vehicle::engine::EngineState;
use rsf_vehicle::{Kind, Vehicle};
use serde_json::Value;

use crate::probe::{V, inventory};
use crate::vector::Leaf;
use crate::vehicle::crane_vector;
use crate::vehicle::engine::Engine;
use crate::vehicle::engine::train_decay::{TrainDecay, front_track};

/// A host without the model (a vector bench's bare entity) is unmodelled there, not a failed restore.
const UNMODELLED: &str = crate::vector::fields::UNMODELLED;

const BOAT: &[Kind] = &[Kind::Rowboat, Kind::Rhib];
const CAR: &[Kind] = &[Kind::ModularCar];
const BIKE: &[Kind] = &[Kind::Bike];
const CRANE: &[Kind] = &[Kind::Crane];
/// `PlayerHelicopter`: shares ModularCar's `lastEngineOnTime` path.
const HELI: &[Kind] = &[Kind::Heli];
const TRAIN: &[Kind] = &[Kind::Train];

fn model<'w>(w: &'w World, e: Entity, kinds: &[Kind]) -> Option<&'w Vehicle> {
    w.get::<Engine>(e).map(|en| &en.0).filter(|v| kinds.contains(&v.kind))
}

fn get<T: Leaf>(w: &World, e: Entity, kinds: &[Kind], f: fn(&Vehicle) -> T) -> Option<V> {
    model(w, e, kinds).map(|v| f(v).to_v(w))
}

fn set<T: Leaf>(w: &mut World, e: Entity, j: &Value, kinds: &[Kind], f: fn(&mut Vehicle, T)) -> Result<(), String> {
    let x = T::from_json(j, w)?;
    let mut en = w.get_mut::<Engine>(e).filter(|en| kinds.contains(&en.0.kind)).ok_or(UNMODELLED)?;
    f(&mut en.0, x);
    Ok(())
}

/// `VehicleEngineController.EngineState`: Off, Starting, On.
fn engine_state(i: i32) -> EngineState {
    match i {
        1 => EngineState::Starting,
        2 => EngineState::On,
        _ => EngineState::Off,
    }
}

/// `driverSeatInputs` as the vector's parallel arrays, in insertion order.
fn seats_read(w: &World, e: Entity, f: fn(&(u64, SeatInputs)) -> V) -> Option<V> {
    model(w, e, CAR).map(|v| V::Json(Value::Array(v.car.seats.iter().map(|s| f(s).json()).collect())))
}

/// One array of the dictionary: each setter sizes it to its array, as the vector's arrays share a length.
fn seats_set<T>(w: &mut World, e: Entity, j: &Value, dec: fn(&Value, &World) -> Result<T, String>, f: fn(&mut (u64, SeatInputs), T)) -> Result<(), String> {
    let xs = j.as_array().ok_or_else(|| format!("can't decode {j}"))?.iter().map(|x| dec(x, w)).collect::<Result<Vec<T>, _>>()?;
    let mut en = w.get_mut::<Engine>(e).filter(|en| CAR.contains(&en.0.kind)).ok_or(UNMODELLED)?;
    let seats = &mut en.0.car.seats;
    seats.resize(xs.len(), (0, SeatInputs::default()));
    seats.iter_mut().zip(xs).for_each(|(s, x)| f(s, x));
    Ok(())
}

fn net_id(j: &Value, _: &World) -> Result<u64, String> {
    j.as_u64().ok_or_else(|| format!("not a net id: {j}"))
}

macro_rules! seat_fields {
    ($($path:literal => $dec:expr, |$s:ident| $get:expr, |$m:ident, $x:ident| $put:expr;)*) => {$(
        inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| seats_read(w, e, |$s| $get),
                set: Some(|w, e, j| seats_set(w, e, j, $dec, |$m, $x| $put)),
            }
        }
    )*};
}

// field: ModularCar.driverSeatInputs; ModularCar.DriverSeatInputs.{steerInput, throttleInput, brakeInput, steerMod, handbrakeInput}
seat_fields! {
    "driverSeatInputs.Keys.*" => net_id, |s| V::Id(s.0), |m, x| m.0 = x;
    "driverSeatInputs.Values.*.steerInput" => f32::from_json, |s| V::F32(s.1.steer), |m, x| m.1.steer = x;
    "driverSeatInputs.Values.*.throttleInput" => f32::from_json, |s| V::F32(s.1.throttle), |m, x| m.1.throttle = x;
    "driverSeatInputs.Values.*.brakeInput" => f32::from_json, |s| V::F32(s.1.brake), |m, x| m.1.brake = x;
    "driverSeatInputs.Values.*.steerMod" => bool::from_json, |s| V::Bool(s.1.steer_mod), |m, x| m.1.steer_mod = x;
    "driverSeatInputs.Values.*.handbrakeInput" => bool::from_json, |s| V::Bool(s.1.handbrake), |m, x| m.1.handbrake = x;
}

/// field: BaseBoat.gasPedal
inventory::submit! {
    crate::watch::Field { path: "gasPedal", read: |w, e| get(w, e, BOAT, |v| v.boat.gas_pedal), set: Some(|w, e, j| set(w, e, j, BOAT, |v, x| v.boat.gas_pedal = x)) }
}

/// field: BaseBoat.steering
inventory::submit! {
    crate::watch::Field { path: "steering", read: |w, e| get(w, e, BOAT, |v| v.boat.steering), set: Some(|w, e, j| set(w, e, j, BOAT, |v, x| v.boat.steering = x)) }
}

/// field: RHIB.targetGasPedal
inventory::submit! {
    crate::watch::Field {
        path: "targetGasPedal",
        read: |w, e| get(w, e, &[Kind::Rhib], |v| v.boat.target_gas),
        set: Some(|w, e, j| set(w, e, j, &[Kind::Rhib], |v, x| v.boat.target_gas = x)),
    }
}

/// field: MotorRowboat.lastHadDriverTime
inventory::submit! {
    crate::watch::Field {
        path: "lastHadDriverTime",
        read: |w, e| get(w, e, BOAT, |v| v.boat.last_had_driver),
        set: Some(|w, e, j| set(w, e, j, BOAT, |v, x| v.boat.last_had_driver = x)),
    }
}

/// field: ModularCar.lastEngineOnTime
inventory::submit! {
    crate::watch::Field {
        path: "lastEngineOnTime",
        read: |w, e| get(w, e, CAR, |v| v.car.last_engine_on_time).or_else(|| get(w, e, HELI, |v| v.heli.last_engine_on_time)),
        set: Some(|w, e, j| match model(w, e, HELI) {
            Some(_) => set(w, e, j, HELI, |v, x| v.heli.last_engine_on_time = x),
            None => set(w, e, j, CAR, |v, x| v.car.last_engine_on_time = x),
        }),
    }
}

/// field: ModularCar.lastSetEngineState
inventory::submit! {
    crate::watch::Field {
        path: "lastSetEngineState",
        read: |w, e| get(w, e, CAR, |v| v.car.last_set_engine_state as i32),
        set: Some(|w, e, j| set(w, e, j, CAR, |v, x: i32| v.car.last_set_engine_state = engine_state(x))),
    }
}

/// field: Bike._throttle
inventory::submit! {
    crate::watch::Field { path: "_throttle", read: |w, e| get(w, e, BIKE, |v| v.ride.throttle), set: Some(|w, e, j| set(w, e, j, BIKE, |v, x| v.ride.throttle = x)) }
}

/// field: Bike.inBurnoutMode
inventory::submit! {
    crate::watch::Field { path: "inBurnoutMode", read: |w, e| get(w, e, BIKE, |v| v.ride.burnout), set: Some(|w, e, j| set(w, e, j, BIKE, |v, x| v.ride.burnout = x)) }
}

/// field: MagnetCrane.extensionInput
inventory::submit! {
    crate::watch::Field {
        path: "extensionInput",
        read: |w, e| get(w, e, CRANE, |v| v.crane.extension_input),
        set: Some(|w, e, j| set(w, e, j, CRANE, |v, x| v.crane.extension_input = x)),
    }
}

/// field: MagnetCrane.raiseArmInput
inventory::submit! {
    crate::watch::Field {
        path: "raiseArmInput",
        read: |w, e| get(w, e, CRANE, |v| v.crane.raise_arm_input),
        set: Some(|w, e, j| set(w, e, j, CRANE, |v, x| v.crane.raise_arm_input = x)),
    }
}

/// field: MagnetCrane.yawInput
inventory::submit! {
    crate::watch::Field { path: "yawInput", read: |w, e| get(w, e, CRANE, |v| v.crane.yaw_input), set: Some(|w, e, j| set(w, e, j, CRANE, |v, x| v.crane.yaw_input = x)) }
}

/// field: MagnetCrane.handbrakeOn
inventory::submit! {
    crate::watch::Field { path: "handbrakeOn", read: |w, e| get(w, e, CRANE, |v| v.crane.handbrake_on), set: Some(|w, e, j| set(w, e, j, CRANE, |v, x| v.crane.handbrake_on = x)) }
}

/// field: MagnetCrane.brakeInput
inventory::submit! {
    crate::watch::Field { path: "brakeInput", read: |w, e| get(w, e, CRANE, |v| v.crane.brake_input), set: Some(|w, e, j| set(w, e, j, CRANE, |v, x| v.crane.brake_input = x)) }
}

/// field: MagnetCrane.lastDrivenTime
inventory::submit! {
    crate::watch::Field {
        path: "lastDrivenTime",
        read: |w, e| get(w, e, CRANE, |v| v.crane.last_driven_time),
        set: Some(|w, e, j| set(w, e, j, CRANE, |v, x| v.crane.last_driven_time = x)),
    }
}

/// field: TrainCar.localTrackSelection
inventory::submit! {
    crate::watch::Field {
        path: "localTrackSelection",
        read: |w, e| get(w, e, TRAIN, |v| v.train.track_selection),
        set: Some(|w, e, j| set(w, e, j, TRAIN, |v, x| v.train.track_selection = x)),
    }
}

/// field: TrainCar.initialSpawnTime
inventory::submit! {
    crate::watch::Field {
        path: "initialSpawnTime",
        read: |w, e| w.get::<crate::vehicle::engine::train_car::BogieYaws>(e).map(|y| V::F32(y.spawned)),
        set: Some(|w, e, j| {
            let x = f32::from_json(j, w)?;
            w.get_mut::<crate::vehicle::engine::train_car::BogieYaws>(e).ok_or(UNMODELLED)?.spawned = x;
            Ok(())
        }),
    }
}

/// field: TrainCar.decayTickSpacing
inventory::submit! {
    crate::watch::Field {
        path: "decayTickSpacing",
        read: |w, e| crate::deployable::ctx::is(w, e, "TrainCar").then_some(V::F32(crate::vehicle::engine::train_car::DECAY_TICK_SPACING)),
        set: None,
    }
}

fn train_decay(w: &World, e: Entity) -> Option<&TrainDecay> {
    w.get::<crate::vehicle::Vehicle>(e).filter(|_| crate::deployable::ctx::is(w, e, "TrainCar")).map(|v| &v.train_decay)
}

fn set_train_decay<T: Leaf>(w: &mut World, e: Entity, j: &Value, f: fn(&mut TrainDecay, T)) -> Result<(), String> {
    let x = T::from_json(j, w)?;
    train_decay(w, e).ok_or(UNMODELLED)?;
    f(&mut w.get_mut::<crate::vehicle::Vehicle>(e).ok_or(UNMODELLED)?.train_decay, x);
    Ok(())
}

/// field: TrainCar.decayingFor
inventory::submit! {
    crate::watch::Field { path: "decayingFor", read: |w, e| train_decay(w, e).map(|d| V::F32(d.decaying_for)), set: Some(|w, e, j| set_train_decay(w, e, j, |d, x| d.decaying_for = x)) }
}

/// field: TrainCar.lastDecayTick
inventory::submit! {
    crate::watch::Field { path: "lastDecayTick", read: |w, e| train_decay(w, e).map(|d| V::F32(d.last_tick)), set: Some(|w, e, j| set_train_decay(w, e, j, |d, x| d.last_tick = x)) }
}

/// field: TrainCar.spawnOrigin
inventory::submit! {
    crate::watch::Field {
        path: "spawnOrigin",
        read: |w, e| train_decay(w, e).map(|d| V::from(d.spawn_origin)).or_else(|| crane_vector::spawn_origin(w, e)),
        set: Some(|w, e, j| match model(w, e, CRANE) {
            Some(_) => crane_vector::set_spawn_origin(w, e, j),
            None => set_train_decay(w, e, j, |d, x| d.spawn_origin = x),
        }),
    }
}

/// field: CompleteTrain.disposed
inventory::submit! {
    // ours' train is rebuilt from the couplings at each use, never a stale object
    crate::watch::Field { path: "completeTrain.disposed", read: |w, e| train_decay(w, e).map(|_| V::Bool(false)), set: None }
}

/// field: TrainTrackSpline.isStation
inventory::submit! {
    crate::watch::Field { path: "_frontTrackSection.isStation", read: |w, e| front_track(w, e).map(|s| V::Bool(s.is_station)), set: None }
}

/// field: TrainTrackSpline.aboveGroundSpawn
inventory::submit! {
    crate::watch::Field { path: "_frontTrackSection.aboveGroundSpawn", read: |w, e| front_track(w, e).map(|s| V::Bool(s.above_ground_spawn)), set: None }
}

/// field: BuildingBlock.forceSkinRefresh
inventory::submit! {
    crate::watch::Field {
        path: "forceSkinRefresh",
        read: |w, e| w.get::<crate::building::block_port::BlockState>(e).map(|s| V::Bool(s.force_skin_refresh)),
        set: Some(|w, e, j| {
            let x = bool::from_json(j, w)?;
            w.get_mut::<crate::building::block_port::BlockState>(e).ok_or(UNMODELLED)?.force_skin_refresh = x;
            Ok(())
        }),
    }
}
