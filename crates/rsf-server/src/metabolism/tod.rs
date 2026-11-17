//! The server's sky clock, `TOD_Sky.Cycle` (Assembly-CSharp-firstpass TOD_Time /
//! TOD_CycleParameters): an f32 `Hour` on a date, moved every frame in 1/30 s steps of
//! `1440 / DayLengthInMinutes` linear seconds through `TimeCurve`, each step a `DateTime.AddHours`
//! (Mono: whole milliseconds) that the `DateTime` setter turns back into an f32 hour. Read by
//! `Climate.GetTemperature` and saved as EnvSync's `environment.dateTime`. A replayed window runs
//! vanilla's recorded frames (`clocks::frames`); its `timeFraction` is not saved: pinned
//! (`tod_phase`, docs/server/METABOLISM.md § Environment).

use bevy_ecs::prelude::*;

use crate::conn::convars::ConsoleVars;

const TICKS_PER_DAY: i64 = 864_000_000_000;
const TICKS_PER_MS: i64 = 10_000;
const TICKS_MASK: i64 = 0x3FFF_FFFF_FFFF_FFFF;
/// `1f / 30f`.
const STEP: f32 = 1.0 / 30.0;

/// `TOD_Time.timeCurve` / `timeCurveInverse`: keys `[time, value, in, out]`, looping.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeCurves {
    curve: Vec<[f32; 4]>,
    inverse: Vec<[f32; 4]>,
}

impl TimeCurves {
    /// port: TOD_Time.ApproximateCurve — `TimeCurve` sampled at hours 0..=24, kept rising.
    #[crate::probe::hit]
    pub fn new(samples: &[f32; 25]) -> Self {
        let mut num = -0.01f32;
        let vals: Vec<f32> = samples
            .iter()
            .map(|&s| {
                num = (num + 0.01).max(s);
                num
            })
            .collect();
        let hours = (0..25).map(|i| i as f32);
        Self {
            curve: linear_tangents(hours.clone().zip(vals.iter().copied())),
            inverse: linear_tangents(vals.iter().copied().zip(hours)),
        }
    }
}

/// port: TOD_Time.CalculateLinearTangents
#[crate::probe::hit]
fn linear_tangents(pts: impl Iterator<Item = (f32, f32)>) -> Vec<[f32; 4]> {
    let mut k: Vec<[f32; 4]> = pts.map(|(t, v)| [t, v, 0.0, 0.0]).collect();
    for i in 0..k.len() {
        if i > 0 {
            k[i][2] = (k[i][1] - k[i - 1][1]) / (k[i][0] - k[i - 1][0]);
        }
        if i + 1 < k.len() {
            k[i][3] = (k[i + 1][1] - k[i][1]) / (k[i + 1][0] - k[i][0]);
        }
    }
    k
}

/// `AnimationCurve.Evaluate` under `WrapMode.Loop`.
fn looped(keys: &[[f32; 4]], x: f32) -> f32 {
    let (lo, hi) = (keys[0][0], keys[keys.len() - 1][0]);
    let x = if x < lo || x > hi {
        let (r, d) = (hi - lo, x - lo);
        (d - (d / r).floor() * r) + lo
    } else {
        x
    };
    crate::math::curve::evaluate(keys, x)
}

/// port: DateTime.AddHours (Mono): whole milliseconds, rounded half away from zero.
#[crate::probe::hit]
fn add_hours(ticks: i64, hours: f64) -> i64 {
    ticks + (hours * 3_600_000.0 + if hours >= 0.0 { 0.5 } else { -0.5 }) as i64 * TICKS_PER_MS
}

/// `TOD_CycleParameters`: the date (days since 0001-01-01) and `Hour`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cycle {
    day: i64,
    pub hour: f32,
}

impl Cycle {
    /// port: TOD_CycleParameters.DateTime (set) — Mono sums the parts in double, one f32 store.
    #[crate::probe::hit]
    pub fn from_ticks(ticks: i64) -> Self {
        let (day, r) = (ticks.div_euclid(TICKS_PER_DAY), ticks.rem_euclid(TICKS_PER_DAY));
        let (h, r) = (r / 36_000_000_000, r % 36_000_000_000);
        let (m, r) = (r / 600_000_000, r % 600_000_000);
        let (s, ms) = (r / 10_000_000, r % 10_000_000 / TICKS_PER_MS);
        let hour = h as f64 + m as f64 / 60.0 + s as f64 / 3600.0 + ms as f64 / 3_600_000.0;
        Self { day, hour: hour as f32 }
    }

    /// `Cycle.Year`, `Month`, `Day` (proleptic Gregorian, as `DateTime`).
    pub fn date(self) -> (i32, i32, i32) {
        let z = self.day + 306;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        (y as i32, m as i32, d as i32)
    }

    /// port: TOD_CycleParameters.DateTime (get)
    #[crate::probe::hit]
    pub fn ticks(self) -> i64 {
        let midnight = self.day * TICKS_PER_DAY;
        if self.hour > 0.0 { add_hours(midnight, f64::from(self.hour)) } else { midnight }
    }
}

/// The clock and `TOD_Time.timeFraction`.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct TodClock {
    pub cycle: Cycle,
    pub fraction: f32,
    /// `DateTimeKind` bits of the loaded `dateTime` (the getter's `Utc`).
    kind: i64,
    curves: TimeCurves,
    /// The baked `DayLengthInMinutes` (`env.daylength` overrides it).
    pub(super) day_length: f32,
    /// The clock as loaded, for the save's replay of recorded frames.
    pub loaded: Option<Box<TodClock>>,
    /// `timeFraction` was pinned (or found unpinned) at the first update.
    pub(crate) phased: bool,
}

impl TodClock {
    /// port: EnvSync.Load — `Cycle.DateTime = DateTime.FromBinary(dateTime)`.
    #[crate::probe::hit]
    pub fn load(binary: i64, curves: TimeCurves, day_length: f32) -> Self {
        let cycle = Cycle::from_ticks(binary & TICKS_MASK);
        let mut c = Self { cycle, fraction: 0.0, kind: binary & !TICKS_MASK, curves, day_length, loaded: None, phased: false };
        c.loaded = Some(Box::new(c.clone()));
        c
    }

    /// `ToBinary` of the getter's value.
    pub fn binary(&self) -> i64 {
        self.kind | self.cycle.ticks()
    }

    /// port: TOD_Time.ApplyTimeCurve
    #[crate::probe::hit]
    fn apply_time_curve(&self, delta: f32) -> f32 {
        let hour = self.cycle.hour;
        let num = looped(&self.curves.inverse, hour) + delta;
        let d = looped(&self.curves.curve, num) - hour;
        if num >= 24.0 {
            d + ((num as i32) / 24 * 24) as f32
        } else if num < 0.0 {
            d + (((num as i32) / 24 - 1) * 24) as f32
        } else {
            d
        }
    }

    /// port: TOD_Time.Update (one frame; `AddSeconds` → `AddHours` with the time curve; the
    /// OnSecond…OnSunset events have no server listener).
    #[crate::probe::hit]
    pub fn frame(&mut self, delta: f32, day_length: f32) {
        if day_length <= 0.0 {
            return;
        }
        let rate = 1440.0 / day_length;
        let mut left = self.fraction + delta;
        for _ in 0..(left / STEP).floor() as i32 + 1 {
            let step = if left >= STEP { STEP } else { 0.0 };
            let hours = self.apply_time_curve(step * rate / 3600.0);
            self.cycle = Cycle::from_ticks(add_hours(self.cycle.ticks(), f64::from(hours)));
            left -= step;
        }
        self.fraction = left;
    }
}

/// `env.progresstime` and `env.daylength` over the baked TOD_Time: the day length, `None`
/// while stopped.
pub(super) fn day_length(world: &World, baked: f32) -> Option<f32> {
    let vars = world.get_resource::<ConsoleVars>();
    let var = |n| vars.and_then(|v| v.get(n));
    let progress = var("env.progresstime").is_none_or(|v| v.eq_ignore_ascii_case("true"));
    progress.then(|| var("env.daylength").and_then(|v| v.parse().ok()).unwrap_or(baked))
}

/// Each frame of this step (vanilla's recorded ones in a replayed window, else the sim's).
pub fn update(world: &mut World) {
    let Some(c) = world.get_resource::<TodClock>() else { return };
    let baked = c.day_length;
    if !c.phased {
        let phase = super::tod_phase::pin(world, c);
        let mut c = world.resource_mut::<TodClock>();
        c.phased = true;
        if let Some(f) = phase {
            c.fraction = f;
            c.loaded.iter_mut().for_each(|l| l.fraction = f);
        }
    }
    let dts = crate::clocks::frames::take_due(world).unwrap_or_else(|| vec![crate::determinism::start::delta(world)]);
    if let Some(length) = day_length(world, baked) {
        let mut c = world.resource_mut::<TodClock>();
        for dt in dts {
            c.frame(dt, length);
        }
    }
    super::rain_grace::update(world);
}

/// `TOD_Sky.Cycle.Hour`.
pub fn hour(world: &World) -> Option<f32> {
    world.get_resource::<TodClock>().map(|c| c.cycle.hour)
}

/// `Cycle.Hour` as a `LateUpdate` (an invoke) reads it: this frame's `TOD_Time.Update` already ran.
pub fn late_hour(world: &World) -> Option<f32> {
    let c = world.get_resource::<TodClock>()?;
    let Some(dt) = crate::clocks::frames::current(world) else { return Some(c.cycle.hour) };
    let length = day_length(world, c.day_length)?;
    let mut c = c.clone();
    c.frame(dt, length);
    Some(c.cycle.hour)
}

/// port: EnvSync.Save's `dateTime` — on a replay's recorded frames, the loaded clock run over
/// every frame vanilla ran before its save at `time` (the live clock's frames are shifted by the
/// packet delay); else the live clock.
#[crate::probe::hit]
pub fn save_binary(world: &World, time: f32) -> Option<i64> {
    let c = world.get_resource::<TodClock>()?;
    let replayed = c.loaded.as_deref().zip(day_length(world, c.day_length)).and_then(|(l, len)| {
        let loaded = world.get_resource::<crate::persist::clocks::LoadedAt>()?.time;
        let dts = crate::clocks::save_clock::frames_between(world, loaded, time)?;
        let mut r = l.clone();
        dts.into_iter().for_each(|dt| r.frame(dt, len));
        Some(r.binary())
    });
    Some(replayed.unwrap_or_else(|| c.binary()))
}

impl TodClock {
    /// Sets the clock (the fidelity director's scenes).
    pub fn set_binary(&mut self, binary: i64) {
        self.cycle = Cycle::from_ticks(binary & TICKS_MASK);
        self.kind = binary & !TICKS_MASK;
        self.loaded = None;
    }

    /// port: ConVar.Env.time (set) — `Cycle.Hour = value`, the date kept.
    #[crate::probe::hit]
    pub fn set_hour(&mut self, hour: f32) {
        self.cycle.hour = hour;
    }

    /// Sets `Hour` and the date (days since 0001-01-01) field by field, as a plugin does.
    pub fn set_cycle(&mut self, day: i64, hour: f32) {
        self.cycle = Cycle { day, hour };
        self.loaded = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: i64 = 0x4000_0000_0000_0000 | (738_000 * TICKS_PER_DAY + 12 * 36_000_000_000);

    #[test]
    fn the_cycle_keeps_whole_milliseconds() {
        let c = Cycle::from_ticks(NOON & TICKS_MASK);
        assert_eq!(c.ticks(), NOON & TICKS_MASK);
        assert_eq!(TodClock::load(NOON, TimeCurves::new(&std::array::from_fn(|h| h as f32)), 80.0).binary(), NOON);
        let odd = (NOON & TICKS_MASK) + 1234 * TICKS_PER_MS;
        let back = Cycle::from_ticks(odd).ticks();
        assert!(back % TICKS_PER_MS == 0 && (back - odd).abs() <= 4 * TICKS_PER_MS, "f32 Hour keeps ~3.4 ms at noon");
    }

    #[test]
    fn the_cycle_date_is_gregorian() {
        assert_eq!(Cycle { day: 0, hour: 0.0 }.date(), (1, 1, 1));
        assert_eq!(Cycle { day: 719_162, hour: 0.0 }.date(), (1970, 1, 1));
        assert_eq!(Cycle { day: 738_944, hour: 0.0 }.date(), (2024, 2, 29));
    }

    #[test]
    fn a_frame_runs_whole_steps_and_keeps_the_rest() {
        let mut c = TodClock::load(NOON, TimeCurves::new(&std::array::from_fn(|h| h as f32)), 80.0);
        c.frame(0.05, 80.0);
        let moved = ((c.binary() - NOON) as f64 / 1e7) as f32;
        assert!((moved - 0.6).abs() < 0.002, "one 1/30 s step at 18× is 0.6 game s: {moved}");
        assert!((c.fraction - (0.05 - STEP)).abs() < 1e-6);
    }
}
