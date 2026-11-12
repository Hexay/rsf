//! `VehicleEngineController<T>`: Off / Starting / On held in the owner's flags, the startup
//! invoke, the run conditions. The generic controller can't be probed: its owners' vectors check it.

use crate::env::{Env, is_waterlogged};
use crate::flags::ON;
use crate::{Vehicle, fuel};

/// The controller's constructor arguments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineDef {
    pub startup_time: f32,
    /// `engineStartingFlag` (`Reserved1` unless the owner passes another).
    pub starting_flag: i32,
    /// The prefab sets a `waterloggedPoint`.
    pub waterlogged_point: bool,
}

impl Default for EngineDef {
    fn default() -> Self {
        Self { startup_time: 0.5, starting_flag: crate::flags::RESERVED1, waterlogged_point: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineState {
    Off,
    Starting,
    On,
}

/// `EngineStateFrom(flags)` / `CurEngineState`.
pub fn state_from(def: &EngineDef, flags: i32) -> EngineState {
    if flags & def.starting_flag == def.starting_flag {
        EngineState::Starting
    } else if flags & ON == ON {
        EngineState::On
    } else {
        EngineState::Off
    }
}

pub fn state(v: &Vehicle) -> EngineState {
    state_from(&v.engine, v.flags)
}

pub const FINISH_STARTING: &str = "FinishStartingEngine";

/// port: VehicleEngineController.TryStartEngine
pub fn try_start_engine(env: &mut dyn Env, v: &mut Vehicle) {
    if v.dead || state(v) != EngineState::Off {
        return;
    }
    if !can_run_engine(env, v) {
        crate::on_engine_start_failed(env, v);
        return;
    }
    let starting = v.engine.starting_flag;
    env.set_flags(v, starting, ON);
    env.invoke(v.id, FINISH_STARTING, v.engine.startup_time);
}

/// port: VehicleEngineController.FinishStartingEngine — the startup invoke.
pub fn finish_starting_engine(env: &mut dyn Env, v: &mut Vehicle) {
    if v.dead || state(v) == EngineState::On {
        return;
    }
    let starting = v.engine.starting_flag;
    env.set_flags(v, ON, starting);
}

/// port: VehicleEngineController.StopEngine (+ CancelEngineStart)
pub fn stop_engine(env: &mut dyn Env, v: &mut Vehicle) {
    let s = state(v);
    if s == EngineState::Off {
        return;
    }
    if s == EngineState::Starting {
        env.cancel_invoke(v.id, FINISH_STARTING);
    }
    let starting = v.engine.starting_flag;
    env.set_flags(v, 0, ON | starting);
}

/// port: VehicleEngineController.CheckEngineState
pub fn check_engine_state(env: &mut dyn Env, v: &mut Vehicle) {
    if state(v) != EngineState::Off && !can_run_engine(env, v) {
        stop_engine(env, v);
    }
}

/// port: VehicleEngineController.CanRunEngine
pub fn can_run_engine(env: &mut dyn Env, v: &mut Vehicle) -> bool {
    crate::meets_engine_requirements(env, v) && fuel::has_fuel(env, &mut v.fuel, false) && !is_waterlogged(env, v) && !v.dead
}

/// port: VehicleEngineController.TickFuel
pub fn tick_fuel(env: &mut dyn Env, v: &mut Vehicle, per_second: f32) -> i32 {
    if state(v) != EngineState::On {
        return 0;
    }
    let dt = env.fixed_dt();
    fuel::try_use_fuel(env, &mut v.fuel, dt, per_second)
}
