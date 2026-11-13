//! The rain grace period: while `weather.rain_grace_active` is set every weather pick is Clear
//! (`Climate.GetWeatherPreset`). A restored world restarts it from EnvSync's
//! `rainGraceStartTicks` while still inside `weather.rain_grace_period` game hours; a 10 s check
//! then clears it. A fresh world (EnvSync.ServerInit's `InitRainGracePeriod`) has no TOD clock here.

use bevy_ecs::prelude::*;

use super::tod::TodClock;
use crate::conn::convars::{ConsoleVars, to_bool};

const ACTIVE: &str = "weather.rain_grace_active";
const CHECK_EVERY: f64 = 10.0;

/// `Climate.RainGraceStartTicks` and the pending `CheckRainGracePeriod` (sim seconds).
#[derive(Resource, Debug, Clone, Copy)]
pub struct RainGrace {
    start_ticks: i64,
    next_check: f64,
}

/// `ConVar.Weather.rain_grace_active`.
pub fn active(world: &World) -> bool {
    world.get_resource::<ConsoleVars>().and_then(|v| v.get(ACTIVE)).is_some_and(to_bool)
}

fn period(world: &World) -> f32 {
    world.get_resource::<ConsoleVars>().and_then(|v| v.get("weather.rain_grace_period")?.parse().ok()).unwrap_or(18.0)
}

fn now(world: &World) -> f64 {
    world.get_resource::<crate::sim::SimTime>().map_or(0.0, |t| t.now.as_secs_f64())
}

/// `(float)(Cycle.Ticks - RainGraceStartTicks) / 3.6E+10f >= rain_grace_period`.
fn over(world: &World, start: i64) -> Option<bool> {
    let ticks = world.get_resource::<TodClock>()?.cycle.ticks();
    Some(f64::from((ticks - start) as f32) / f64::from(3.6e10_f32) >= f64::from(period(world)))
}

fn set_active(world: &mut World, on: bool) {
    if let Some(mut v) = world.get_resource_mut::<ConsoleVars>() {
        v.set(ACTIVE, if on { "True" } else { "False" });
    }
}

/// port: Climate.RestoreRainGracePeriod (EnvSync.Load)
#[crate::probe::hit]
pub fn restore(world: &mut World, start_ticks: i64) {
    if period(world) <= 0.0 || start_ticks <= 0 || over(world, start_ticks).is_none_or(|o| o) {
        return;
    }
    let next_check = now(world) + CHECK_EVERY;
    world.insert_resource(RainGrace { start_ticks, next_check });
    set_active(world, true);
}

/// port: Climate.CheckRainGracePeriod (InvokeRepeating 10 s) → EndRainGracePeriod
#[crate::probe::hit]
pub fn update(world: &mut World) {
    let Some(g) = world.get_resource::<RainGrace>().copied() else { return };
    if now(world) < g.next_check {
        return;
    }
    if over(world, g.start_ticks).is_none_or(|o| o) {
        world.remove_resource::<RainGrace>();
        set_active(world, false);
    } else {
        world.resource_mut::<RainGrace>().next_check += CHECK_EVERY;
    }
}
