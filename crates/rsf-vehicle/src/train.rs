//! `TrainEngine` (workcart, locomotive): the driver's throttle notches (0.55 s hold repeat), horn
//! (`Reserved8`), track selection, engine requirements, the fixed step (the train's tick, fuel burn,
//! sync vars, the lights off driverless) and the hazard check. Track geometry and collisions are
//! the engine's ([`crate::complete_train`]).

use crate::complete_train::{self, CompleteTrain};
use crate::engine::{self, EngineState};
use crate::env::{Env, has_driver, is_driver, traced};
use crate::flags::{ON, RESERVED8};
use crate::input::{InputState, button};
use crate::math::{clamp, lerp};
use crate::Vehicle;

const RESERVED5: i32 = 0x800;
const RESERVED6: i32 = 0x4000;
const RESERVED10: i32 = 0x4_0000;
/// `EngineSpeeds.Zero` (`Rev_Hi` 0 … `Fwd_Hi` 6).
pub const ZERO: i32 = 3;
const MAX_THROTTLE: i32 = 6;
const MIN_THROTTLE: i32 = 0;
/// `Player.clientTickInterval` (convar `player.tickrate` 32).
const CLIENT_TICK_INTERVAL: f32 = 1.0 / 32.0;
pub const CHECK_FOR_HAZARDS: &str = "CheckForHazards";
const CLEAR_RECENT_DRIVER: &str = "ClearRecentDriver";
const SEND_SYNC_VARS: &str = "SendPackedSyncVarQueue";

/// The engine's driver state and prefab fields, with its train.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Train {
    /// `CurThrottleSetting`
    pub throttle: i32,
    pub button_hold: f32,
    /// `localTrackSelection` (Default 0, Left 1, Right 2).
    pub track_selection: i32,
    pub idle_fuel_per_sec: f32,
    pub max_fuel_per_sec: f32,
    pub engine_force: f32,
    pub max_speed: f32,
    pub slowed_max_vel: f32,
    pub health_fraction: f32,
    /// `rigidBody.mass` / `linearDamping`.
    pub mass: f32,
    pub damping: f32,
    pub ct: CompleteTrain,
    /// `FuelAmountSync`, `NumConnectedCarsSync`, `LinedUpToUnloadSync`.
    pub syncs: [i32; 3],
}

/// port: TrainEngine.GetThrottleFraction
pub fn throttle_fraction(t: &Train) -> f32 {
    [-1.0, -0.5, -0.2, 0.0, 0.2, 0.5, 1.0].get(t.throttle as usize).copied().unwrap_or(0.0)
}

/// port: TrainEngine.GetEnginePowerMultiplier
fn power_multiplier(t: &Train, min_percent: f32) -> f32 {
    if t.health_fraction > 0.4 { 1.0 } else { lerp(min_percent, 1.0, (f64::from(t.health_fraction) / f64::from(0.4f32)) as f32) }
}

/// port: TrainEngine.GetThrottleForce
pub fn get_throttle_force(v: &Vehicle) -> f32 {
    if v.dead {
        return 0.0;
    }
    let t = &v.train;
    let frac = if engine::state(v) == EngineState::On { throttle_fraction(t) } else { 0.0 };
    let top = cur_top_speed(v);
    let want = clamp((f64::from(t.max_speed) * f64::from(frac)) as f32, -top, top);
    let force = (f64::from(t.engine_force) * f64::from(power_multiplier(t, 0.75))) as f32;
    let speed = t.ct.track_speed;
    if frac > 0.0 && speed < want {
        force
    } else if frac < 0.0 && speed > want {
        -force
    } else {
        0.0
    }
}

/// port: TrainEngine.GetCurTopSpeed() — `EngineIsSlowed` is `Reserved10`.
pub fn cur_top_speed(v: &Vehicle) -> f32 {
    let t = &v.train;
    let mut num = (f64::from(t.max_speed) * f64::from(power_multiplier(t, 0.5))) as f32;
    if v.flags & RESERVED10 != 0 {
        num = clamp(num, -t.slowed_max_vel, t.slowed_max_vel);
    }
    num
}

/// port: TrainEngine.HasThrottleInput()
pub fn has_throttle_input(v: &Vehicle) -> bool {
    engine::state(v) == EngineState::On && v.train.throttle != ZERO
}

/// port: TrainEngine.SetThrottle
fn set_throttle(env: &mut dyn Env, v: &mut Vehicle, throttle: i32) {
    if v.train.throttle != throttle {
        v.train.throttle = throttle;
        env.client_rpc_sbyte(v.id, "SetThrottle", throttle as i8);
    }
}

/// port: TrainCar.SetTrackSelection
fn set_track_selection(env: &mut dyn Env, v: &mut Vehicle, selection: i32) {
    if v.train.track_selection != selection {
        v.train.track_selection = selection;
        env.client_rpc_sbyte(v.id, "SetTrackSelection", selection as i8);
    }
}

/// port: TrainEngine.PlayerServerInput — a fresh FORWARD/BACKWARD starts an engine that is off;
/// running, each press (then every 0.55 s held) moves the throttle a notch.
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, player: u64) {
    traced(env, "TrainEngine.PlayerServerInput", Some(v.id), &[], |env| {
        if !is_driver(env, v.id, player) {
            return;
        }
        let old = v.flags;
        let horn = if engine::state(v) == EngineState::Off {
            if input.just_pressed(button::FORWARD) || input.just_pressed(button::BACKWARD) {
                engine::try_start_engine(env, v, player);
            }
            false
        } else {
            if !throttle_input(env, v, input, button::FORWARD, 1) {
                throttle_input(env, v, input, button::BACKWARD, -1);
            }
            input.is_down(button::FIRE_PRIMARY)
        };
        let selection = if input.is_down(button::LEFT) { 1 } else if input.is_down(button::RIGHT) { 2 } else { 0 };
        set_track_selection(env, v, selection);
        let (on, off) = if horn { (RESERVED8, 0) } else { (0, RESERVED8) };
        env.flags_scope(v, old, on, off);
    })
}

/// `ProcessThrottleInput`: `true` while `b` is held.
fn throttle_input(env: &mut dyn Env, v: &mut Vehicle, input: &InputState, b: i32, step: i32) -> bool {
    if !input.is_down(b) {
        return false;
    }
    if input.just_pressed(b) {
        step_throttle(env, v, step);
        v.train.button_hold = 0.0;
    } else {
        v.train.button_hold = (f64::from(v.train.button_hold) + f64::from(CLIENT_TICK_INTERVAL)) as f32;
        if v.train.button_hold > 0.55 {
            step_throttle(env, v, step);
            v.train.button_hold = 0.4;
        }
    }
    true
}

/// port: TrainEngine.IncreaseThrottle
/// port: TrainEngine.DecreaseThrottle
fn step_throttle(env: &mut dyn Env, v: &mut Vehicle, step: i32) {
    let limit = if step > 0 { MAX_THROTTLE } else { MIN_THROTTLE };
    if v.train.throttle != limit {
        set_throttle(env, v, v.train.throttle + step);
    }
}

/// port: TrainEngine.PlayerDismounted — the horn off.
pub fn player_dismounted(env: &mut dyn Env, v: &mut Vehicle) {
    // BaseVehicle's: the `recentDrivers` queue itself is not modelled (the server ignores it)
    env.invoke(v.id, CLEAR_RECENT_DRIVER, 3.0);
    let old = v.flags;
    env.flags_scope(v, old, 0, RESERVED8);
}

/// port: TrainEngine.LightToggle — the driver's.
pub fn light_toggle(env: &mut dyn Env, v: &mut Vehicle, player: u64) {
    traced(env, "TrainEngine.LightToggle", Some(v.id), &[], |env| {
        if !is_driver(env, v.id, player) {
            return;
        }
        let old = v.flags;
        let (on, off) = if old & RESERVED5 != 0 { (0, RESERVED5) } else { (RESERVED5, 0) };
        env.flags_scope(v, old, on, off);
    })
}

/// port: TrainEngine.MeetsEngineRequirements — a driver or a set throttle, and someone aboard
/// (else `vehicle.trainskeeprunning`, false).
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    traced(env, "TrainEngine.MeetsEngineRequirements", Some(v.id), &[], |env| {
        if !has_driver(env, v.id) && v.train.throttle == ZERO {
            return false;
        }
        traced(env, "CompleteTrain.AnyPlayersOnTrain", None, &[], |env| env.any_players_on_train(v.id))
    })
}

/// port: TrainEngine.ServerFlagsChanged — the lights and the hazard check come on with the engine;
/// off, the hazard flag clears. (`TrainCar`'s rebuild on a coupling flag is not modelled.)
pub fn on_flags_changed(env: &mut dyn Env, v: &mut Vehicle, old: i32, next: i32) {
    traced(env, "TrainEngine.ServerFlagsChanged", Some(v.id), &[], |env| {
        let scope = v.flags;
        if next & ON != 0 && old & ON == 0 {
            env.flags_scope(v, scope, RESERVED5, 0);
            env.invoke(v.id, CHECK_FOR_HAZARDS, 0.0);
        } else if next & ON == 0 && old & ON != 0 {
            env.cancel_invoke(v.id, CHECK_FOR_HAZARDS);
            env.flags_scope(v, scope, 0, RESERVED6);
        }
    })
}

/// port: TrainEngine.CheckForHazards (1 ± 0.1 s while on): past 4.5 m/s, a hazard within
/// `Lerp(40, 325, |speed| / 20)` m.
pub fn check_for_hazards(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "TrainEngine.CheckForHazards", Some(v.id), &[], |env| {
        let old = v.flags;
        let speed = v.train.ct.track_speed;
        let hazard = if speed > 4.5 || speed < -4.5 {
            let max = lerp(40.0, 325.0, (f64::from(speed.abs()) * f64::from(0.05f32)) as f32);
            traced(env, "TrainTrackSpline.HasValidHazardWithin", None, &[], |env| env.train_hazard(v.id, max, speed))
        } else {
            false
        };
        let (on, off) = if hazard { (RESERVED6, 0) } else { (0, RESERVED6) };
        env.flags_scope(v, old, on, off);
    })
}

/// port: TrainEngine.VehicleFixedUpdate — `TrainCar`'s train tick, the engine check, then running:
/// the burn and the sync vars; off: the lights out once nobody drives.
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "TrainEngine.VehicleFixedUpdate", Some(v.id), &[], |env| {
        crate::base::stationary_scope(env, v, true);
        let dt = env.fixed_dt();
        complete_train::update_tick(env, v, dt);
        engine::check_engine_state(env, v);
        if engine::state(v) == EngineState::On {
            let per_second = lerp(v.train.idle_fuel_per_sec, v.train.max_fuel_per_sec, throttle_fraction(&v.train).abs());
            engine::tick_fuel(env, v, per_second);
            let fuel = crate::fuel::get_fuel_amount(env, &v.fuel);
            let syncs = [fuel, v.train.ct.num_cars, v.train.ct.lined_up];
            if syncs[..2] != v.train.syncs[..2] {
                // QueueSyncVar → WarmupSyncVars; LinedUpToUnloadSync goes out at once (SV_SyncVarSend)
                env.invoke(v.id, SEND_SYNC_VARS, 0.0333);
            }
            v.train.syncs = syncs;
        } else if v.flags & RESERVED5 != 0 && !has_driver(env, v.id) {
            let old = v.flags;
            env.flags_scope(v, old, 0, RESERVED5);
        }
    })
}
