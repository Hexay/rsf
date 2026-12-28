//! The rsf-vectors `Port` for this crate: rebuilds the vehicle a vector's fn runs on (the owner for
//! `EntityFuelSystem` and `VehicleModuleEngine` fns), runs the port, reports through [`oracle`].

mod boat;
mod boat_motion;
mod build;
mod dpv;
mod horse;
mod observe;
mod oracle;
mod player_boat;
mod rider;
mod storage;
mod sub;
mod train;

use std::collections::HashSet;

use rsf_vectors::check::{Observed, Port};
use rsf_vectors::format::f32_of;
use rsf_vectors::{Node, Vector};
use serde_json::Value;

use crate::env::Ret;
use crate::input::InputState;
use crate::{car, fuel, module_engine};
use oracle::VehOracle;

pub use oracle::UNRECORDED;
pub use storage::{EngineItems, load_engine_items};

const KNOWN: &[&str] = &[
    "ModularCar.PlayerServerInput",
    "Bike.PlayerServerInput",
    "Snowmobile.PlayerServerInput",
    "ModularCar.MeetsEngineRequirements",
    "Bike.MeetsEngineRequirements",
    "Snowmobile.MeetsEngineRequirements",
    "ModularCar.OnEngineStartFailed",
    "Bike.OnEngineStartFailed",
    "Snowmobile.OnEngineStartFailed",
    "ModularCar.GetMaxDriveForce",
    "ModularCar.HasAnyWorkingEngines",
    "ModularCar.TickFuel",
    "ModularCar.RefreshEngineState",
    "ModularCar.OnFlagsChanged",
    "ModularCar.GetThrottleInput",
    "ModularCar.GetBrakeInput",
    "ModularCar.GetSteerInput",
    "ModularCar.GetHandbrakeInput",
    "ModularCar.GetFuelFraction",
    "VehicleModuleEngine.VehicleFixedUpdate",
    "VehicleModuleEngine.RefreshPerformanceStats",
    "VehicleModuleEngine.OnEngineStateChanged",
    "VehicleModuleEngine.GetMaxDriveForce",
    "EntityFuelSystem.HasFuel",
    "EntityFuelSystem.TryUseFuel",
    "EntityFuelSystem.GetFuelAmount",
    "EntityFuelSystem.GetFuelFraction",
    "BaseHelicopter.PlayerServerInput",
    "PlayerHelicopter.MeetsEngineRequirements",
    "PlayerHelicopter.OnEngineStartFailed",
    "PlayerHelicopter.SetDefaultInputState",
    "PlayerHelicopter.VehicleFixedUpdate",
    "PlayerHelicopter.OnFlagsChanged",
    "MotorRowboat.PlayerServerInput",
    "MotorRowboat.VehicleFixedUpdate",
    "RHIB.VehicleFixedUpdate",
    "MotorRowboat.EngineToggle",
    "MotorRowboat.EngineOnEligible",
    "BaseSubmarine.PlayerServerInput",
    "BaseSubmarine.MeetsEngineRequirements",
    "BaseSubmarine.OnEngineStartFailed",
    "BaseSubmarine.VehicleFixedUpdate",
    "BaseSubmarine.ServerFlagsChanged",
    "TrainEngine.PlayerServerInput",
    "TrainEngine.MeetsEngineRequirements",
    "TrainEngine.VehicleFixedUpdate",
    "TrainEngine.ServerFlagsChanged",
    "TrainEngine.CheckForHazards",
    "TrainEngine.PlayerDismounted",
    "TrainEngine.LightToggle",
    "BaseSubmarine.LightToggle",
    "DiverPropulsionVehicle.PlayerServerInput",
    "DiverPropulsionVehicle.MeetsEngineRequirements",
    "DiverPropulsionVehicle.OnEngineStartFailed",
    "DiverPropulsionVehicle.LightToggle",
    "DiverPropulsionVehicle.VehicleFixedUpdate",
    "DiverPropulsionVehicle.SendClientFuelInfo",
    "HumanFuelSystem.HasFuel",
    "HumanFuelSystem.TryUseFuel",
    "HumanFuelSystem.GetFuelAmount",
    "HumanFuelSystem.GetFuelFraction",
    "RidableHorse.PlayerServerInput",
    "RidableHorse.UpdateStamina",
    "RidableHorse.ReplenishStamina",
];

/// `engine_items`: truth items.json's engine parts (empty: the storage vectors skip).
/// `shore`: truth's shore map of the capture's world (none: shore-distance vectors skip).
#[derive(Default)]
pub struct VehiclePort {
    pub engine_items: EngineItems,
    pub shore: Option<crate::shore::Shore>,
}

impl Port for VehiclePort {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        if v.f == "EngineStorage.RefreshLoadoutData" {
            return Some(skip_unrecorded(|| storage::run(v, probed, &self.engine_items)));
        }
        if boat_motion::handles(v) {
            return Some(boat_motion::run(v));
        }
        if player_boat::handles(&v.f) {
            return Some(skip_unrecorded(|| player_boat::run(v, probed, self.shore.as_ref())));
        }
        KNOWN.contains(&v.f.as_str()).then(|| skip_unrecorded(|| run(v, probed)))
    }
}

/// A leaf the vector holds no answer for ([`UNRECORDED`]) skips the vector; other panics stay.
fn skip_unrecorded(f: impl FnOnce() -> Result<Observed, String>) -> Result<Observed, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(p) => match p.downcast::<String>() {
            Ok(s) if s.starts_with(UNRECORDED) => Err(*s),
            Ok(s) => std::panic::resume_unwind(s),
            Err(p) => std::panic::resume_unwind(p),
        },
    }
}

fn arg_f32(v: &Vector, k: &str) -> Result<f32, String> {
    v.args.get(k).and_then(f32_of).ok_or_else(|| format!("arg {k} not recorded"))
}

fn arg_i64(v: &Vector, k: &str) -> Result<i64, String> {
    v.args.get(k).and_then(Value::as_i64).ok_or_else(|| format!("arg {k} not recorded"))
}

fn input_of(v: &Vector) -> Result<InputState, String> {
    let d = v.args.get("inputState.current.mouseDelta").and_then(Value::as_array).ok_or("arg inputState.current.mouseDelta not recorded")?;
    let axis = |i: usize| d.get(i).and_then(f32_of).ok_or("mouseDelta axis");
    Ok(InputState {
        buttons: arg_i64(v, "inputState.current.buttons")? as i32,
        previous: arg_i64(v, "inputState.previous.buttons")? as i32,
        mouse_dx: axis(0)?,
        mouse_dy: axis(1)?,
    })
}

/// The vehicle node the fn runs on: `this`, the car holding a module, or the fuel system's owner
/// (the vehicle whose tank is the system's first graph node).
fn owner(v: &Vector) -> Result<&Node, String> {
    let this = v.this().ok_or("no this node")?;
    let is_veh = |n: &&Node| build::kind_of(&n.ty).is_some();
    if this.ty == "HumanFuelSystem" {
        let id = build::i64_of(this, "vehilceRef.uid").ok_or("vehilceRef not recorded")? as u64;
        return v.pre.node(id).filter(is_veh).ok_or_else(|| "human fuel system's vehicle not in graph".into());
    }
    if this.ty == "EntityFuelSystem" {
        let tank = v.pre.nodes.get(1).and_then(|n| n.id);
        let tank_of = |n: &Node| ["engineController.FuelSystem.", build::BOAT_FUEL].iter().find_map(|p| build::i64_of(n, &format!("{p}fuelStorageInstance.uid"))).map(|t| t as u64);
        return v.pre.nodes.iter().filter(is_veh).find(|n| tank.is_some() && tank_of(n) == tank).ok_or_else(|| format!("fuel system owner {} not ported", v.pre.nodes.get(2).map_or("?", |n| n.ty.as_str())));
    }
    if this.ty == "VehicleModuleEngine" {
        let id = this.id.ok_or("module id")?;
        let has = |n: &&Node| n.v.get("children").and_then(Value::as_array).is_some_and(|c| c.iter().any(|x| x.as_u64() == Some(id)));
        return v.pre.nodes.iter().filter(is_veh).find(has).ok_or_else(|| "module's car not in graph".into());
    }
    Some(this).filter(is_veh).ok_or_else(|| format!("{} is not a ported vehicle", this.ty))
}

fn run(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let n = owner(v)?;
    let mut veh = build::vehicle_of(&v.pre, n)?;
    let module = v.ent.and_then(|e| veh.car.modules.iter().position(|m| m.engine.is_some_and(|x| x.id == e)));
    let mut o = VehOracle::new(v, probed);
    let env: &mut dyn crate::env::Env = &mut o;
    let method = v.f.split_once('.').map_or("", |(_, m)| m);
    let ret = match (v.f.split_once('.').map_or("", |(t, _)| t), method) {
        (_, "PlayerServerInput") => {
            let player = arg_i64(v, "player")? as u64;
            crate::player_server_input(env, &mut veh, &input_of(v)?, player);
            None
        }
        (_, "LightToggle") => {
            crate::light_toggle(env, &mut veh, arg_i64(v, "player")? as u64);
            None
        }
        (_, "MeetsEngineRequirements") => crate::meets_engine_requirements(env, &veh).ret(),
        (_, "OnEngineStartFailed") => {
            crate::on_engine_start_failed(env, &veh);
            None
        }
        ("ModularCar", "GetMaxDriveForce") => car::get_max_drive_force(env, &veh).ret(),
        ("ModularCar", "HasAnyWorkingEngines") => car::has_any_working_engines(env, &veh).ret(),
        ("ModularCar", "TickFuel") => {
            car::tick_fuel(env, &mut veh, arg_f32(v, "fuelUsedPerSecond")?);
            None
        }
        ("ModularCar", "RefreshEngineState") => car::refresh_engine_state(env, &mut veh).ret(),
        ("ModularCar", "OnFlagsChanged") => {
            let (old, next) = (arg_i64(v, "old")? as i32, arg_i64(v, "next")? as i32);
            car::on_flags_changed(env, &mut veh, old, next);
            None
        }
        ("PlayerHelicopter", "SetDefaultInputState") => {
            crate::heli::set_default_input_state(env, &mut veh);
            None
        }
        ("PlayerHelicopter", "VehicleFixedUpdate") => {
            crate::heli::fixed_update(env, &mut veh);
            None
        }
        ("PlayerHelicopter", "OnFlagsChanged") => {
            crate::heli::on_flags_changed(env, &mut veh);
            None
        }
        ("RHIB", "VehicleFixedUpdate") => {
            crate::boat::fixed_update(env, &mut veh);
            None
        }
        ("MotorRowboat", "VehicleFixedUpdate") => {
            crate::boat::rowboat_fixed_update(env, &mut veh);
            None
        }
        ("MotorRowboat", "EngineToggle") => {
            crate::boat::engine_toggle(env, &mut veh, v.args.get("wantsOn").and_then(Value::as_bool).ok_or("arg wantsOn")?);
            None
        }
        ("BaseSubmarine", "VehicleFixedUpdate") => {
            crate::sub::fixed_update(env, &mut veh);
            None
        }
        ("TrainEngine", m @ ("VehicleFixedUpdate" | "ServerFlagsChanged" | "CheckForHazards" | "PlayerDismounted")) => {
            match m {
                "VehicleFixedUpdate" => crate::train::fixed_update(env, &mut veh),
                "CheckForHazards" => crate::train::check_for_hazards(env, &mut veh),
                "PlayerDismounted" => crate::train::player_dismounted(env, &mut veh),
                _ => crate::train::on_flags_changed(env, &mut veh, arg_i64(v, "old")? as i32, arg_i64(v, "next")? as i32),
            }
            None
        }
        ("BaseSubmarine", "ServerFlagsChanged") => {
            crate::sub::on_flags_changed(env, &mut veh, arg_i64(v, "old")? as i32, arg_i64(v, "next")? as i32);
            None
        }
        ("RidableHorse", "UpdateStamina") => {
            let swimming = crate::horse_move::swimming(&veh);
            crate::horse::update_stamina(env, &mut veh, arg_f32(v, "delta")?, swimming);
            None
        }
        ("RidableHorse", "ReplenishStamina") => {
            crate::horse::replenish_stamina(env, &mut veh, arg_f32(v, "amount")?);
            None
        }
        ("MotorRowboat", "EngineOnEligible") => crate::boat::engine_on_eligible(env, &mut veh).ret(),
        ("DiverPropulsionVehicle", "VehicleFixedUpdate") => {
            crate::dpv::fixed_update(env, &mut veh);
            None
        }
        ("DiverPropulsionVehicle", "SendClientFuelInfo") => {
            crate::dpv::send_client_fuel_info(env, &mut veh);
            None
        }
        ("ModularCar", "GetThrottleInput") => car::get_throttle_input(env, &veh).ret(),
        ("ModularCar", "GetBrakeInput") => car::get_brake_input(env, &veh).ret(),
        ("ModularCar", "GetSteerInput") => car::get_steer_input(env, &veh).ret(),
        ("ModularCar", "GetHandbrakeInput") => car::get_handbrake_input(env, &veh).ret(),
        ("ModularCar", "GetFuelFraction") => car::get_fuel_fraction(env, &veh).ret(),
        ("VehicleModuleEngine", m) => {
            let i = module.ok_or("engine module not on its car")?;
            let parts = veh.car.modules[i].parts;
            match m {
                "VehicleFixedUpdate" => {
                    car::module_fixed_update(env, &mut veh, i);
                    None
                }
                "GetMaxDriveForce" => module_engine::get_max_drive_force(env, &veh.car.modules[i].engine.ok_or("engine")?).ret(),
                _ => {
                    let e = veh.car.modules[i].engine.as_mut().ok_or("engine")?;
                    if m == "RefreshPerformanceStats" {
                        module_engine::refresh_performance_stats(env, e, parts);
                    } else {
                        let (old, new) = (arg_i64(v, "oldState")? as i32, arg_i64(v, "newState")? as i32);
                        module_engine::on_engine_state_changed(env, e, parts, old, new);
                    }
                    None
                }
            }
        }
        (_, "HasFuel") => fuel::has_fuel(env, &mut veh.fuel, v.args.get("forceCheck").and_then(Value::as_bool).ok_or("arg forceCheck")?).ret(),
        (_, "TryUseFuel") => fuel::try_use_fuel(env, &mut veh.fuel, arg_f32(v, "seconds")?, arg_f32(v, "fuelUsedPerSecond")?).ret(),
        (_, "GetFuelAmount") => fuel::get_fuel_amount(env, &veh.fuel).ret(),
        (_, "GetFuelFraction") => fuel::get_fuel_fraction(env, &veh.fuel).ret(),
        _ => return Err(format!("{} not dispatched", v.f)),
    };
    o.out.insert(veh.id, veh);
    Ok(o.observe(ret))
}
