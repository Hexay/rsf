//! The events' `entity::invoke` timers that run on lockstep's `InvokeHandler` under vanilla's
//! method names (`entity::invoke_lockstep::method`); `repeat` is `InvokeRepeating`'s period.

use bevy_ecs::prelude::*;

use super::Timer;

/// (timer, handler method, repeat).
const ALL: [(Timer, &str, f32); 12] = [
    (Timer::ChargeThink, "ExcavatorSignalComputer.ChargeThink", super::excavator_signal::CHARGE_THINK_PERIOD),
    (Timer::StopTransmitting, "ExcavatorSignalComputer.StopTransmitting", -1.0),
    (Timer::Hunt(super::hunt::Timer::StartEvent), "EggHuntEvent.StartEvent", -1.0),
    (Timer::Hunt(super::hunt::Timer::Cooldown), "EggHuntEvent.Cooldown", -1.0),
    (Timer::Hunt(super::hunt::Timer::DoNetworkUpdate), "EggHuntEvent.DoNetworkUpdate", -1.0),
    (Timer::HeliDestroy, "PatrolHelicopterAI.DestroyMe", -1.0),
    (Timer::HeliClearFlares, "PatrolHelicopter.ClearFlares", -1.0),
    (Timer::MakeLootable, "SupplyDrop.MakeLootable", -1.0),
    (Timer::CheckNightLight, "SupplyDrop.CheckNightLight", super::supply_drop::NIGHT_LIGHT_PERIOD),
    (Timer::SignalFinishUp, "SupplySignal.FinishUp", -1.0),
    (Timer::SmokeFinishUp, "SmokeGrenade.FinishUp", -1.0),
    (Timer::CheckForWater, "SmokeGrenade.CheckForWater", super::smoke_grenade::WATER_CHECK_PERIOD),
];

fn row(t: Timer) -> Option<&'static (Timer, &'static str, f32)> {
    ALL.iter().find(|r| r.0 == t)
}

pub fn method(t: Timer) -> Option<&'static str> {
    row(t).map(|r| r.1)
}

pub fn repeat(t: Timer) -> f32 {
    row(t).map_or(-1.0, |r| r.2)
}

/// The handler's call of `method`, when it is one of these.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    ALL.iter().find(|r| r.1 == method).is_some_and(|r| {
        super::run_timer(world, e, r.0);
        true
    })
}
