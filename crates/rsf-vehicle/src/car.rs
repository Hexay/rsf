//! `ModularCar`: per-seat driver inputs, its engine requirements (working engine modules), the
//! engine state refresh, the modules' fuel burn.

use serde_json::Value;

use crate::engine::{self, EngineState};
use crate::env::{Env, get_speed, has_driver, is_waterlogged, traced};
use crate::input::{InputState, button};
use crate::math::{clamp, clamp01, pow};
use crate::module_engine::{self, EngineModule, EngineParts};
use crate::Vehicle;

/// `ModularCar.DriverSeatInputs`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SeatInputs {
    pub steer: f32,
    pub steer_mod: bool,
    pub brake: f32,
    pub throttle: f32,
    pub handbrake: bool,
}

/// An attached module (`AttachedModuleEntities` order); `engine` for a `VehicleModuleEngine`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Module {
    pub id: u64,
    pub engine: Option<EngineModule>,
    pub parts: Option<EngineParts>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Car {
    /// `driverSeatInputs`, insertion order.
    pub seats: Vec<(u64, SeatInputs)>,
    pub modules: Vec<Module>,
    pub last_engine_on_time: f32,
    pub last_set_engine_state: EngineState,
    pub death: crate::modular_inventory::CarDeath,
    /// The car Rigidbody's PhysX mass and force state: a vector's, or a live car's (rsf-server vehicle/car_body_live.rs).
    pub body: rsf_physics::rigid::body::Body,
    /// The server world's change tick at `body`'s last transform sync (rsf-server vehicle/car_sync.rs).
    pub synced_tick: u32,
    /// Owners (net ids) of `body`'s boxes moved before `synced_tick` and not yet re-placed by a sync.
    pub unsynced: Vec<u64>,
    /// `body` was built by a live server, not set by a vector: its unported paths drop it instead of failing.
    pub live_body: bool,
    /// BaseModularVehicle `TotalMass` and `realLocalCOM` (AddMass/RemoveMass).
    pub total_mass: f32,
    pub real_local_com: crate::math::V3,
    /// `prevCOMMultiplier`
    pub prev_com_multiplier: crate::math::V3,
    /// `carPhysics` once a live server simulates the car (rsf-server vehicle/car_px.rs).
    pub physics: Option<crate::car_physics::State>,
    /// `prevPosition`, `prevRotation` (`DetermineIfStationary`; unsaved, so zero after a load).
    pub prev_pose: (crate::math::V3, crate::math::Quat),
    /// ModularCar `lastPosWasBad`, and `lastGoodPos`, `lastGoodRot` (unsaved).
    pub last_pos_was_bad: bool,
    pub last_good: (crate::math::V3, crate::math::Quat),
    /// `CarLock.wrongCodes`, `lastWrongTime` (`None`: never).
    pub wrong_codes: i32,
    pub last_wrong_time: Option<f32>,
    /// BaseModularVehicle `disablePhysics` (a car lift holds it kinematic), `inEditableLocation`, `immuneToDecay`,
    /// `prevEditable`.
    pub disable_physics: bool,
    pub in_editable_location: bool,
    pub immune_to_decay: bool,
    pub prev_editable: bool,
}

impl Default for Car {
    fn default() -> Self {
        Self {
            seats: Vec::new(),
            modules: Vec::new(),
            last_engine_on_time: 0.0,
            last_set_engine_state: EngineState::Off,
            death: Default::default(),
            body: Default::default(),
            synced_tick: 0,
            unsynced: Vec::new(),
            live_body: false,
            total_mass: 0.0,
            real_local_com: [0.0; 3],
            prev_com_multiplier: [0.0; 3],
            physics: None,
            prev_pose: ([0.0; 3], [0.0; 4]),
            last_pos_was_bad: false,
            last_good: ([0.0; 3], [0.0; 4]),
            wrong_codes: 0,
            last_wrong_time: None,
            disable_physics: false,
            in_editable_location: false,
            immune_to_decay: false,
            prev_editable: false,
        }
    }
}

/// port: ModularCar.PlayerServerInput — the modules' own input (`BaseVehicleModule`) is not ported.
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, "ModularCar.PlayerServerInput", Some(v.id), &[], |env| driver_input(env, v, input, player))
}

fn driver_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    let Some((seat, true)) = env.seat_of(v.id, player) else { return };
    let car = &mut v.car;
    let i = match car.seats.iter().position(|(s, _)| *s == seat) {
        Some(i) => i,
        None => {
            car.seats.push((seat, SeatInputs::default()));
            car.seats.len() - 1
        }
    };
    let s = &mut car.seats[i].1;
    s.steer = input.steer(s.steer);
    s.steer_mod = input.is_down(button::SPRINT);
    s.handbrake = input.is_down(button::DUCK);
    let pedal = input.pedal();
    let speed = get_speed(env, "GroundVehicle.GetSpeed", v.id);
    let s = &mut v.car.seats[i].1;
    if speed > 3.0 && pedal < -0.1 {
        s.throttle = 0.0;
        s.brake = -pedal;
    } else {
        s.throttle = pedal;
        s.brake = 0.0;
    }
    if engine::state(v) == EngineState::Off && input.start_press() {
        engine::try_start_engine(env, v, player);
    }
}

/// port: ModularCar.GetThrottleInput
pub fn get_throttle_input(env: &mut dyn Env, v: &Vehicle) -> f32 {
    traced(env, "ModularCar.GetThrottleInput", Some(v.id), &[], |_| clamp(v.car.seats.iter().fold(0.0, |a, (_, s)| a + s.throttle), -1.0, 1.0))
}

/// port: ModularCar.GetBrakeInput
pub fn get_brake_input(env: &mut dyn Env, v: &Vehicle) -> f32 {
    traced(env, "ModularCar.GetBrakeInput", Some(v.id), &[], |_| clamp01(v.car.seats.iter().fold(0.0, |a, (_, s)| a + s.brake)))
}

/// port: ModularCar.GetSteerInput
pub fn get_steer_input(env: &mut dyn Env, v: &Vehicle) -> f32 {
    traced(env, "ModularCar.GetSteerInput", Some(v.id), &[], |_| clamp(v.car.seats.iter().fold(0.0, |a, (_, s)| a + s.steer), -1.0, 1.0))
}

/// port: ModularCar.GetHandbrakeInput
pub fn get_handbrake_input(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "ModularCar.GetHandbrakeInput", Some(v.id), &[], |_| v.car.seats.iter().any(|(_, s)| s.handbrake))
}

/// port: ModularCar.PlayerDismounted's `driverSeatInputs.Remove(seat)`.
pub fn seat_dismounted(v: &mut Vehicle, seat: u64) {
    v.car.seats.retain(|(s, _)| *s != seat);
}

/// port: ModularCar.GetMaxDriveForce (+ RollOffDriveForce)
pub fn get_max_drive_force(env: &mut dyn Env, v: &Vehicle) -> f32 {
    traced(env, "ModularCar.GetMaxDriveForce", Some(v.id), &[], |env| {
        let mut sum = 0.0f32;
        for m in &v.car.modules {
            if let Some(e) = &m.engine {
                sum += module_engine::get_max_drive_force(env, e);
            }
        }
        roll_off_drive_force(sum)
    })
}

fn roll_off_drive_force(sum: f32) -> f32 {
    (pow(0.999_917_5, sum) as f64 * sum as f64) as f32
}

/// [`get_max_drive_force`] for a caller without an `Env`; not traced.
pub fn max_drive_force(v: &Vehicle) -> f32 {
    roll_off_drive_force(v.car.modules.iter().filter_map(|m| m.engine.as_ref()).fold(0.0, |sum, e| sum + module_engine::max_drive_force(e)))
}

/// port: ModularCar.HasAnyWorkingEngines
pub fn has_any_working_engines(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "ModularCar.HasAnyWorkingEngines", Some(v.id), &[], |env| get_max_drive_force(env, v) > 0.0)
}

/// port: ModularCar.MeetsEngineRequirements
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "ModularCar.MeetsEngineRequirements", Some(v.id), &[], |env| has_any_working_engines(env, v) && has_driver(env, v.id))
}

/// port: ModularCar.OnEngineStartFailed
pub fn on_engine_start_failed(env: &mut dyn Env, v: &Vehicle) {
    traced(env, "ModularCar.OnEngineStartFailed", Some(v.id), &[], |env| {
        let arg = !has_any_working_engines(env, v) || is_waterlogged(env, v);
        env.client_rpc(v.id, "EngineStartFailed", Some(arg));
    })
}

/// port: ModularCar.OnFlagsChanged — `v.flags` is `next` already.
pub fn on_flags_changed(env: &mut dyn Env, v: &mut Vehicle, old: i32, next: i32) {
    let args = [("old", Value::from(old)), ("next", Value::from(next))];
    traced(env, "ModularCar.OnFlagsChanged", Some(v.id), &args, |env| {
        if old != next {
            refresh_engine_state(env, v);
        }
    })
}

/// port: ModularCar.RefreshEngineState — the BATTLE_BUS achievement is not ported.
pub fn refresh_engine_state(env: &mut dyn Env, v: &mut Vehicle) -> bool {
    traced(env, "ModularCar.RefreshEngineState", Some(v.id), &[], |env| {
        let cur = engine::state(v);
        if v.car.last_set_engine_state == cur {
            return false;
        }
        if cur == EngineState::Off {
            v.car.last_engine_on_time = env.time();
        }
        let old = v.car.last_set_engine_state as i32;
        for m in &mut v.car.modules {
            if let Some(e) = &mut m.engine {
                module_engine::on_engine_state_changed(env, e, m.parts, old, cur as i32);
            }
        }
        v.car.last_set_engine_state = cur;
        true
    })
}

/// port: VehicleModuleEngine.VehicleFixedUpdate — module `i`'s fuel burn while the engine is on
/// (`IsMovingOrOn` holds then).
pub fn module_fixed_update(env: &mut dyn Env, v: &mut Vehicle, i: usize) {
    let Some(e) = v.car.modules.get(i).and_then(|m| m.engine) else { return };
    traced(env, "VehicleModuleEngine.VehicleFixedUpdate", Some(e.id), &[], |env| {
        if engine::state(v) != EngineState::On || !e.is_usable {
            return;
        }
        let throttle = get_throttle_input(env, v);
        tick_fuel(env, v, module_engine::fuel_per_second(&e, throttle));
    })
}

/// port: ModularCar.GetFuelFraction
pub fn get_fuel_fraction(env: &mut dyn Env, v: &Vehicle) -> f32 {
    traced(env, "ModularCar.GetFuelFraction", Some(v.id), &[], |env| crate::fuel::get_fuel_fraction(env, &v.fuel))
}

/// port: ModularCar.TickFuel
pub fn tick_fuel(env: &mut dyn Env, v: &mut Vehicle, per_second: f32) {
    let args = [("fuelUsedPerSecond", rsf_vectors::format::f32_val(per_second))];
    traced(env, "ModularCar.TickFuel", Some(v.id), &args, |env| {
        engine::tick_fuel(env, v, per_second);
    })
}
