//! The server's sky clock, `TOD_Sky.Cycle` (Assembly-CSharp-firstpass TOD_Time /
//! TOD_CycleParameters): an f32 `Hour` on a date, moved every frame in 1/30 s steps of
//! `1440 / DayLengthInMinutes` linear seconds through `TimeCurve`, each step a `DateTime.AddHours`
//! (Mono: whole milliseconds) that the `DateTime` setter turns back into an f32 hour. Read by
//! `Climate.GetTemperature` and saved as EnvSync's `environment.dateTime`. A replayed window runs
//! vanilla's recorded frames (`clocks::frames`); its `timeFraction` is not saved: pinned
//! (`tod_phase`, docs/server/METABOLISM.md § Environment).

use bevy_ecs::prelude::*;

use crate::conn::convars::ConsoleVars;

pub const TICKS_PER_DAY: i64 = 864_000_000_000;
pub const TICKS_PER_MS: i64 = 10_000;
const TICKS_PER_MINUTE: i64 = 600_000_000;
pub const TICKS_MASK: i64 = 0x3FFF_FFFF_FFFF_FFFF;
/// `1f / 30f`.
pub const STEP: f32 = 1.0 / 30.0;

pub use super::tod_curve::TimeCurves;

/// port: DateTime.AddHours (Mono): whole milliseconds, rounded half away from zero.
#[crate::probe::hit]
fn add_hours(ticks: i64, hours: f64) -> i64 {
    ticks + crate::math::cast::f64_i64(hours * 3_600_000.0 + if hours >= 0.0 { 0.5 } else { -0.5 }) * TICKS_PER_MS
}

/// `TOD_CycleParameters`: the date (days since 0001-01-01) and `Hour`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cycle {
    pub day: i64,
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
    /// `timeFraction` was pinned (or found unpinned).
    pub phased: bool,
    /// The frames run while the pin waits, rerun from `loaded` once pinned.
    pub waited: Vec<f32>,
    /// Seconds of frames the clock still skips (a pinned late start, `tod_phase`).
    pub hold: f32,
    /// Seconds vanilla's end save runs after ours' (`tod_phase::led`).
    pub(super) save_lead: f32,
    /// Vanilla's stalls on a frameless capture: (sim seconds of the EnvSync sample that shows it, seconds of
    /// `Time.time` it lost), added to `hold` as each sample's time passes (`tod_phase::by_time`).
    pub(super) stalls: std::collections::VecDeque<(f64, f32)>,
}

impl TodClock {
    /// port: EnvSync.Load — `Cycle.DateTime = DateTime.FromBinary(dateTime)`.
    #[crate::probe::hit]
    pub fn load(binary: i64, curves: TimeCurves, day_length: f32) -> Self {
        let cycle = Cycle::from_ticks(binary & TICKS_MASK);
        let mut c = Self { cycle, fraction: 0.0, kind: binary & !TICKS_MASK, curves, day_length, loaded: None, phased: false, waited: Vec::new(), hold: 0.0, save_lead: 0.0, stalls: Default::default() };
        c.loaded = Some(Box::new(c.clone()));
        c
    }

    /// `ToBinary` of the getter's value.
    pub fn binary(&self) -> i64 {
        self.kind | self.cycle.ticks()
    }

    /// port: TOD_Time.ApplyTimeCurve
    #[crate::probe::hit]
    fn apply_time_curve(&mut self, delta: f32) -> f32 {
        let hour = self.cycle.hour;
        let num = self.curves.inverse(hour) + delta;
        let d = self.curves.curve(num) - hour;
        if num >= 24.0 {
            d + (crate::math::cast::f32_i32(num) / 24 * 24) as f32
        } else if num < 0.0 {
            d + ((crate::math::cast::f32_i32(num) / 24 - 1) * 24) as f32
        } else {
            d
        }
    }

    /// port: TOD_Time.Update (one frame; `AddSeconds` → `AddHours` with the time curve). Returns
    /// the `OnMinute` events (AddHours' Year…Minute cascade: the new `DateTime` in a later
    /// minute); its other events have no server listener.
    #[crate::probe::hit]
    pub fn frame(&mut self, delta: f32, day_length: f32) -> u32 {
        if day_length <= 0.0 {
            return 0;
        }
        let rate = 1440.0 / day_length;
        let mut left = self.fraction + delta;
        let mut minutes = 0;
        for _ in 0..crate::math::mathf::floor_to_int(left / STEP) + 1 {
            let step = if left >= STEP { STEP } else { 0.0 };
            let hours = self.apply_time_curve(step * rate / 3600.0);
            let old = self.cycle.ticks();
            let new = add_hours(old, f64::from(hours));
            minutes += u32::from(new / TICKS_PER_MINUTE > old / TICKS_PER_MINUTE);
            self.cycle = Cycle::from_ticks(new);
            left -= step;
        }
        self.fraction = left;
        minutes
    }

    /// [`Self::frame`] after `hold` seconds of frames are skipped.
    pub(super) fn advance(&mut self, delta: f32, day_length: f32) -> u32 {
        if self.hold <= 0.0 {
            return self.frame(delta, day_length);
        }
        self.hold -= delta;
        if self.hold >= 0.0 {
            return 0;
        }
        let rest = -self.hold;
        self.hold = 0.0;
        self.frame(rest, day_length)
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
        let length = day_length(world, baked);
        let mut c = world.resource_mut::<TodClock>();
        super::tod_phase::apply(&mut c, phase, length);
    }
    let now = f64::from(world.resource::<crate::sim::SimTime>().seconds());
    let mut c = world.resource_mut::<TodClock>();
    while let Some(&(at, lost)) = c.stalls.front().filter(|s| s.0 <= now) {
        c.stalls.pop_front();
        c.hold += lost;
        tracing::debug!("TOD clock holds {lost:.3} s: vanilla's stall seen at {at:.3}");
    }
    let dts = crate::clocks::frames::take_due(world).unwrap_or_else(|| vec![crate::determinism::start::delta(world)]);
    let mut minutes = 0;
    if let Some(length) = day_length(world, baked) {
        let mut c = world.resource_mut::<TodClock>();
        for dt in dts {
            minutes += c.advance(dt, length);
            if !c.phased {
                c.waited.push(dt);
            }
        }
    }
    crate::deployable::electric::clock::on_minute(world, minutes);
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

/// `Cycle.Hour` as an invoke in vanilla's frame at `Time.time` `frame` reads it: the clock run on through
/// that frame, whichever step of ours takes the invoke. TODO(exact): without recorded frames a step of ours
/// between the frame's start and the invoke already moved the clock past it.
pub fn hour_in_frame(world: &World, frame: f32) -> Option<f32> {
    let c = world.get_resource::<TodClock>()?;
    let length = day_length(world, c.day_length)?;
    let dts = crate::clocks::frames::through(world, frame).unwrap_or_else(|| {
        let time = world.resource::<crate::sim::SimTime>();
        let since = crate::clocks::frames::vanilla_now(world).map(|v| f64::from(frame) - v + f64::from(time.delta));
        since.filter(|&s| s > 0.0).map(|s| s as f32).into_iter().collect()
    });
    let mut c = c.clone();
    dts.into_iter().for_each(|dt| _ = c.advance(dt, length));
    Some(c.cycle.hour)
}

/// port: EnvSync.Save's `dateTime` — on a replay's recorded frames, the loaded clock run over
/// every frame vanilla ran before its save at `time` (the live clock's frames are shifted by the
/// packet delay); else the live clock, run on by a pinned `save_lead`.
#[crate::probe::hit]
pub fn save_binary(world: &World, time: f32) -> Option<i64> {
    let c = world.get_resource::<TodClock>()?;
    let replayed = c.loaded.as_deref().zip(day_length(world, c.day_length)).and_then(|(l, len)| {
        let loaded = world.get_resource::<crate::persist::clocks::LoadedAt>()?.time;
        let dts = crate::clocks::save_clock::frames_between(world, loaded, time)?;
        let mut r = l.clone();
        dts.into_iter().for_each(|dt| {
            r.frame(dt, len);
        });
        Some(r.binary())
    });
    Some(replayed.unwrap_or_else(|| super::tod_phase::led(c, day_length(world, c.day_length))))
}

impl TodClock {
    /// Sets the clock (the fidelity director's scenes).
    pub fn set_binary(&mut self, binary: i64) {
        self.cycle = Cycle::from_ticks(binary & TICKS_MASK);
        self.kind = binary & !TICKS_MASK;
        self.loaded = None;
    }

    /// port: ConVar.Env.set_time — `Cycle.Hour = value`, the date kept.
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
