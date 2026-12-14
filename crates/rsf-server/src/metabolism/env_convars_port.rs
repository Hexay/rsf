//! `ConVar.Env` date and day-length getters over the sky clock (ConVar/Env.cs); `None` = no
//! `TOD_Sky.Instance`. Breadth pass: unwired.

use super::tod::TodClock;

/// port: ConVar.Env.get_time — `Cycle.Hour`, 0 without a sky.
#[crate::probe::hit]
pub fn time(sky: Option<&TodClock>) -> f32 {
    sky.map_or(0.0, |c| c.cycle.hour)
}

/// port: ConVar.Env.get_day —`Cycle.Day`, 0 without a sky.
#[crate::probe::hit]
pub fn day(sky: Option<&TodClock>) -> i32 {
    sky.map_or(0, |c| c.cycle.date().2)
}

/// port: ConVar.Env.get_month
#[crate::probe::hit]
pub fn month(sky: Option<&TodClock>) -> i32 {
    sky.map_or(0, |c| c.cycle.date().1)
}

/// port: ConVar.Env.get_year
#[crate::probe::hit]
pub fn year(sky: Option<&TodClock>) -> i32 {
    sky.map_or(0, |c| c.cycle.date().0)
}

/// port: ConVar.Env.get_daylength — `Time.DayLengthInMinutes` (`env.daylength` when set).
#[crate::probe::hit]
pub fn daylength(sky: Option<&TodClock>, convar: Option<f32>) -> f32 {
    sky.map_or(0.0, |c| convar.unwrap_or(c.day_length))
}

/// port: ConVar.Env.get_progresstime — `Time.ProgressTime` (`env.progresstime`, default true).
#[crate::probe::hit]
pub fn progresstime(sky: Option<&TodClock>, convar: Option<bool>) -> bool {
    sky.is_some() && convar.unwrap_or(true)
}
