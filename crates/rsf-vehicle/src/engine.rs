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

/// Oxide's hooks in the controller (and MotorRowboat.EngineToggle): `Start` / `Stop` returning
/// non-null cancel. `Start`/`Started` pass the player, `None` = the owner's `GetDriver()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineHook {
    Start,
    Started,
    StartFinished,
    Stop,
    Stopped,
}

/// port: VehicleEngineController.TryStartEngine
pub fn try_start_engine(env: &mut dyn Env, v: &mut Vehicle, player: u64) {
    if v.dead || state(v) != EngineState::Off {
        return;
    }
    if !can_run_engine(env, v) {
        crate::on_engine_start_failed(env, v);
        return;
    }
    if env.engine_hook(EngineHook::Start, v.id, Some(player)) {
        return;
    }
    let starting = v.engine.starting_flag;
    env.set_flags(v, starting, ON);
    env.invoke(v.id, FINISH_STARTING, v.engine.startup_time);
    env.engine_hook(EngineHook::Started, v.id, Some(player));
}

/// port: VehicleEngineController.FinishStartingEngine — the startup invoke.
pub fn finish_starting_engine(env: &mut dyn Env, v: &mut Vehicle) {
    if v.dead || state(v) == EngineState::On {
        return;
    }
    let starting = v.engine.starting_flag;
    env.set_flags(v, ON, starting);
    env.engine_hook(EngineHook::StartFinished, v.id, None);
}

/// port: VehicleEngineController.StopEngine (+ CancelEngineStart)
pub fn stop_engine(env: &mut dyn Env, v: &mut Vehicle) {
    let s = state(v);
    if s == EngineState::Off || env.engine_hook(EngineHook::Stop, v.id, None) {
        return;
    }
    if s == EngineState::Starting {
        env.cancel_invoke(v.id, FINISH_STARTING);
    }
    let starting = v.engine.starting_flag;
    env.set_flags(v, 0, ON | starting);
    env.engine_hook(EngineHook::Stopped, v.id, None);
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

#[cfg(test)]
mod tests {
    use super::EngineHook::{Start, StartFinished, Started, Stop, Stopped};
    use super::*;

    /// Fuel and a driver; records the engine hooks, `cancel` answers non-null.
    #[derive(Default)]
    struct Stub {
        hooks: Vec<(EngineHook, Option<u64>)>,
        cancel: Option<EngineHook>,
    }

    impl Env for Stub {
        fn time(&self) -> f32 { 0.0 }
        fn fixed_dt(&self) -> f32 { 0.0625 }
        fn random_range(&mut self, min: f32, _: f32) -> f32 { min }
        fn fuel_item(&mut self, _: u64) -> Option<(i32, i32)> { Some((5, 0)) }
        fn use_item(&mut self, _: u64, _: i32) -> bool { true }
        fn set_flags(&mut self, v: &mut Vehicle, on: i32, off: i32) { v.flags = (v.flags | on) & !off }
        fn invoke(&mut self, _: u64, _: &'static str, _: f32) {}
        fn cancel_invoke(&mut self, _: u64, _: &'static str) {}
        fn client_rpc(&mut self, _: u64, _: &'static str, _: Option<bool>) {}
        fn water_test(&mut self, _: u64) -> bool { false }
        fn speed(&mut self, _: u64) -> f32 { 0.0 }
        fn has_driver(&mut self, _: u64) -> bool { true }
        fn is_driver(&mut self, _: u64, _: u64) -> bool { true }
        fn seat_of(&mut self, _: u64, _: u64) -> Option<(u64, bool)> { None }
        fn flags_scope(&mut self, v: &mut Vehicle, _: i32, on: i32, off: i32) { self.set_flags(v, on, off) }
        fn engine_hook(&mut self, hook: EngineHook, _: u64, player: Option<u64>) -> bool {
            self.hooks.push((hook, player));
            self.cancel == Some(hook)
        }
    }

    #[test]
    fn hooks_fire_at_the_controller_points() {
        let (mut env, mut v) = (Stub::default(), Vehicle { kind: crate::Kind::Bike, ..Vehicle::default() });
        (v.fuel.tank, v.fuel.next_fuel_check_time) = (Some(9), -1.0);
        try_start_engine(&mut env, &mut v, 7);
        assert_eq!(state(&v), EngineState::Starting);
        finish_starting_engine(&mut env, &mut v);
        stop_engine(&mut env, &mut v);
        assert_eq!(env.hooks, [(Start, Some(7)), (Started, Some(7)), (StartFinished, None), (Stop, None), (Stopped, None)]);
        env.hooks.clear();
        env.cancel = Some(Start);
        try_start_engine(&mut env, &mut v, 7);
        assert_eq!((state(&v), env.hooks.as_slice()), (EngineState::Off, &[(Start, Some(7))][..]), "non-null cancels");
        finish_starting_engine(&mut env, &mut v);
        env.cancel = Some(Stop);
        stop_engine(&mut env, &mut v);
        assert_eq!(state(&v), EngineState::On, "a cancelled stop keeps it running");
    }
}
