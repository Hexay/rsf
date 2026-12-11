//! The `vehicles` group's hand field entries: out/emit/fields/vehicles/ (research/emit/FIELDS.md).
//! Most read the engine model ([`Engine`]), guarded to the field's class by its [`Kind`].
// the `/// field:` markers sit on macro invocations (FIELDS.md § Entry)
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;
use rsf_vehicle::engine::EngineState;
use rsf_vehicle::{Kind, Vehicle};
use serde_json::Value;

use crate::probe::{V, inventory};
use crate::vector::Leaf;
use crate::vehicle::engine::Engine;

const BOAT: &[Kind] = &[Kind::Rowboat, Kind::Rhib];
const CAR: &[Kind] = &[Kind::ModularCar];
const BIKE: &[Kind] = &[Kind::Bike];
const CRANE: &[Kind] = &[Kind::Crane];
const TRAIN: &[Kind] = &[Kind::Train];
const HORSE: &[Kind] = &[Kind::Horse];

fn model<'w>(w: &'w World, e: Entity, kinds: &[Kind]) -> Option<&'w Vehicle> {
    w.get::<Engine>(e).map(|en| &en.0).filter(|v| kinds.contains(&v.kind))
}

fn get<T: Leaf>(w: &World, e: Entity, kinds: &[Kind], f: fn(&Vehicle) -> T) -> Option<V> {
    model(w, e, kinds).map(|v| f(v).to_v(w))
}

fn set<T: Leaf>(w: &mut World, e: Entity, j: &Value, kinds: &[Kind], f: fn(&mut Vehicle, T)) -> Result<(), String> {
    let x = T::from_json(j, w)?;
    let mut en = w.get_mut::<Engine>(e).ok_or("no Engine")?;
    if !kinds.contains(&en.0.kind) {
        return Err(format!("a {:?} engine", en.0.kind));
    }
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

/// field: BaseBoat.gasPedal
inventory::submit! {
    crate::watch::Field { path: "gasPedal", read: |w, e| get(w, e, BOAT, |v| v.boat.gas_pedal), set: Some(|w, e, j| set(w, e, j, BOAT, |v, x| v.boat.gas_pedal = x)) }
}

/// field: BaseBoat.steering
inventory::submit! {
    crate::watch::Field { path: "steering", read: |w, e| get(w, e, BOAT, |v| v.boat.steering), set: Some(|w, e, j| set(w, e, j, BOAT, |v, x| v.boat.steering = x)) }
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
        read: |w, e| get(w, e, CAR, |v| v.car.last_engine_on_time),
        set: Some(|w, e, j| set(w, e, j, CAR, |v, x| v.car.last_engine_on_time = x)),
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

/// field: MagnetCrane.spawnOrigin
inventory::submit! {
    crate::watch::Field {
        path: "spawnOrigin",
        read: |w, e| get(w, e, CRANE, |v| rsf_physics::v3(v.crane.spawn_origin[0], v.crane.spawn_origin[1], v.crane.spawn_origin[2])),
        set: Some(|w, e, j| set(w, e, j, CRANE, |v, x: Vec3| v.crane.spawn_origin = [x.x, x.y, x.z])),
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
            w.get_mut::<crate::vehicle::engine::train_car::BogieYaws>(e).ok_or("no BogieYaws")?.spawned = x;
            Ok(())
        }),
    }
}

/// field: RidableHorse.lastRiddenTime
inventory::submit! {
    crate::watch::Field {
        path: "lastRiddenTime",
        read: |w, e| get(w, e, HORSE, |v| v.horse.last_ridden),
        set: Some(|w, e, j| set(w, e, j, HORSE, |v, x| v.horse.last_ridden = x)),
    }
}

/// field: RidableHorse.throttleInput
inventory::submit! {
    crate::watch::Field { path: "throttleInput", read: |w, e| get(w, e, HORSE, |v| v.horse.throttle), set: Some(|w, e, j| set(w, e, j, HORSE, |v, x| v.horse.throttle = x)) }
}

/// field: RidableHorse.steerInput
inventory::submit! {
    crate::watch::Field { path: "steerInput", read: |w, e| get(w, e, HORSE, |v| v.horse.steer), set: Some(|w, e, j| set(w, e, j, HORSE, |v, x| v.horse.steer = x)) }
}

/// field: RidableHorse.duckInputDown
inventory::submit! {
    crate::watch::Field { path: "duckInputDown", read: |w, e| get(w, e, HORSE, |v| v.horse.duck_down), set: Some(|w, e, j| set(w, e, j, HORSE, |v, x| v.horse.duck_down = x)) }
}

/// field: RidableHorse.normalVariation
inventory::submit! {
    crate::watch::Field {
        path: "normalVariation",
        read: |w, e| get(w, e, HORSE, |v| v.horse.normal_variation),
        set: Some(|w, e, j| set(w, e, j, HORSE, |v, x| v.horse.normal_variation = x)),
    }
}

/// field: RidableHorse.avoidanceSteeringInput
inventory::submit! {
    crate::watch::Field {
        path: "avoidanceSteeringInput",
        read: |w, e| get(w, e, HORSE, |v| v.horse.avoid_steer),
        set: Some(|w, e, j| set(w, e, j, HORSE, |v, x| v.horse.avoid_steer = x)),
    }
}

/// field: BuildingBlock.forceSkinRefresh
inventory::submit! {
    crate::watch::Field {
        path: "forceSkinRefresh",
        read: |w, e| w.get::<crate::building::block_port::BlockState>(e).map(|s| V::Bool(s.force_skin_refresh)),
        set: Some(|w, e, j| {
            let x = bool::from_json(j, w)?;
            w.get_mut::<crate::building::block_port::BlockState>(e).ok_or("no BlockState")?.force_skin_refresh = x;
            Ok(())
        }),
    }
}
