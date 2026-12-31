//! Ours' frames on vanilla's recorded frame times (`rsf.pins` `clock_ticks.frames`, SaveClockTap),
//! opt-in (`+rsf.framegrid 1`): once a window opens, the sim steps once per vanilla frame at its `deltaTime` and nowhere
//! between, so a step added or dropped elsewhere moves no later frame. Packets, pinned events and
//! ours' own timers due between two frames run in the later one. Captures without frame records
//! (or past the last one) keep the free 240 fps clock. See docs/net/replay/SESSIONS.md § Frame grid.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::pins::ClockPins;
use crate::gather::pins::SpawnPins;

/// How far past a frame a packet or step may land and still be that frame (f32 `Time.time`
/// stamps; vanilla's shortest frames are ~3.9 ms).
pub const REACH: Duration = Duration::from_micros(500);

/// Half the step of an f32 `Time.time`, seconds: how far off the double it was rounded from can lie.
pub fn half_step(t: f32) -> f64 {
    f64::from(t.next_up() - t) / 2.0
}

/// Each recorded frame as (its `Time.time`, its `deltaTime`): its `frame_tts` entry; without them a
/// run's first frame at its `tt`, each later one the previous plus its own dt.
pub fn recorded(c: &ClockPins) -> Vec<(f64, f32)> {
    let dts: Vec<f32> = c.frames.iter().map(|&d| f32::from_bits(d)).collect();
    if c.frame_tts.len() == dts.len() {
        return c.frame_tts.iter().map(|&t| f64::from(f32::from_bits(t))).zip(dts).collect();
    }
    let mut out = Vec::with_capacity(dts.len());
    for (i, &[at, tt]) in c.frame_runs.iter().enumerate() {
        let end = c.frame_runs.get(i + 1).map_or(dts.len(), |r| r[0] as usize).min(dts.len());
        let mut t = f64::from(f32::from_bits(tt));
        for (k, &dt) in dts.iter().enumerate().take(end).skip(at as usize) {
            if k > at as usize {
                t += f64::from(dt);
            }
            out.push((t, dt));
        }
    }
    out
}

/// Vanilla's frames after the window opened, on the sim clock (packet delay included, as the
/// packets of each frame arrive), with their `deltaTime`s.
#[derive(Resource, Debug, Default)]
pub struct FrameGrid {
    at: Vec<Duration>,
    dt: Vec<f32>,
    /// Each frame's `Time.time` as vanilla's f32 (`at` holds it only to the ns).
    tt: Vec<f32>,
    /// The packets' one-way delay: a frame's own events precede its step by this much.
    lag: Duration,
    /// Sim seconds − vanilla `Time.time` of every frame (lag included).
    shift: f64,
    /// `+rsf.framegrid 1`: the sim steps on these frames only. Off, they only hold the hurt
    /// triggers' ticks off ours' between-frame steps ([`between_frames`]).
    step: bool,
}

/// At the window's opening (`populate::pinned::start_clock`): the grid, when the capture
/// recorded its frames and the pins carry vanilla's clock origin.
pub fn start(world: &mut World) {
    let step = world.resource::<crate::config::ServerConfig>().determ.frame_grid;
    let Some(c) = world.get_resource::<SpawnPins>().map(|p| &p.clocks) else { return };
    let Some(origin) = c.frame_origin.filter(|_| !c.frames.is_empty()) else { return };
    let lag = c.frame_lag;
    let now = world.resource::<crate::sim::SimTime>().now;
    let open = now.as_secs_f64();
    let (mut at, mut dt, mut tt) = (Vec::new(), Vec::new(), Vec::new());
    for (t, d) in recorded(c) {
        let s = open + t - origin + lag;
        if s > open {
            at.push(Duration::from_secs_f64(s));
            dt.push(d);
            tt.push(t as f32);
        }
    }
    if at.is_empty() {
        return;
    }
    tracing::info!("frame grid{}: {} vanilla frames from {:.4}s", if step { "" } else { " (placing only)" }, at.len(), at[0].as_secs_f64() - open);
    world.insert_resource(FrameGrid { at, dt, tt, lag: Duration::from_secs_f64(lag), shift: open - origin + lag, step });
}

/// The stepping grid (`+rsf.framegrid 1`).
fn stepping(world: &World) -> Option<&FrameGrid> {
    world.get_resource::<FrameGrid>().filter(|g| g.step)
}

/// Whether the sim steps on the recorded frames only.
pub fn steps(world: &World) -> bool {
    stepping(world).is_some()
}

/// Whether the step now falls strictly between two of vanilla's frames no further apart than
/// ours' free step: vanilla had no frame here, so an invoke due now ran in the later frame, after
/// that frame's packets (deaths4-sleeperwound-s23: the kick, then the hurt tick). Hitch frames
/// are left alone: ours' timers landing just after one's start would move a whole hitch late.
pub fn between_frames(world: &World) -> bool {
    let Some(g) = world.get_resource::<FrameGrid>() else { return false };
    let s = world.resource::<crate::sim::SimTime>().now;
    let k = g.at.partition_point(|&x| x <= s);
    let (Some(&next), Some(&prev)) = (g.at.get(k), k.checked_sub(1).map(|j| &g.at[j])) else { return false };
    s - prev > REACH && s + REACH < next && next - prev <= crate::sim::frame_period(world)
}

impl FrameGrid {
    /// `+rsf.framegrid 1`: the sim steps on these frames only.
    pub fn steps(&self) -> bool {
        self.step
    }

    /// The first frame whose f32 `Time.time` is at or past `due`: the one InvokeHandler runs it in.
    fn invoke_frame(&self, due: f32) -> usize {
        self.tt.partition_point(|&t| t < due)
    }

    /// The first frame after `now`, while the grid lasts.
    pub fn next_after(&self, now: Duration) -> Option<Duration> {
        self.at.get(self.at.partition_point(|&a| a <= now)).copied()
    }

    /// The last frame at or before `t`, while the grid lasts.
    pub fn floor(&self, t: Duration) -> Option<Duration> {
        let k = self.at.partition_point(|&a| a <= t);
        (k < self.at.len()).then(|| k.checked_sub(1).map(|j| self.at[j])).flatten()
    }

    /// The frame whose `Time.time` is `time` (within [`REACH`]), while the grid lasts.
    pub fn at_time(&self, time: f32) -> Option<Duration> {
        let t = Duration::try_from_secs_f64(self.shift + f64::from(time)).ok()?;
        let k = self.at.partition_point(|&a| a < t);
        [k.checked_sub(1), Some(k)].into_iter().flatten().filter_map(|j| self.at.get(j).copied()).filter(|a| a.abs_diff(t) <= REACH).min_by_key(|a| a.abs_diff(t))
    }

    /// The `Time.time` of the frame `now` steps (within [`REACH`] of its start).
    pub fn time_of(&self, now: Duration) -> Option<f64> {
        let k = self.at.partition_point(|&a| a <= now + REACH).checked_sub(1)?;
        (now.abs_diff(self.at[k]) <= REACH).then(|| f64::from(self.tt[k]))
    }

    /// The `deltaTime` of the frame `now` is on (within [`REACH`] after it), when the step before
    /// (`prev`) was the frame before it (a split step leaves the clock there: `Sim::split_step`).
    pub fn dt_at(&self, prev: Duration, now: Duration) -> Option<f32> {
        let k = self.at.partition_point(|&a| a <= now).checked_sub(1)?;
        let whole = k.checked_sub(1).is_some_and(|j| prev.abs_diff(self.at[j]) <= REACH);
        (now - self.at[k] <= REACH && whole).then(|| self.dt[k])
    }

    /// Where the frame stepped at `now` ends: what is due before belongs to it (the next frame's
    /// packets arrive `lag` after its start).
    pub fn horizon(&self, now: Duration) -> Option<Duration> {
        self.next_after(now + REACH).map(|n| n.saturating_sub(self.lag))
    }
}

/// A recorded frame as Unity's own timers see it.
#[derive(Debug, Clone, Copy)]
pub struct TimerFrame {
    pub start: Duration,
    /// The latest due time it still runs: its `Time.time`'s double lies up to [`half_step`] past the f32.
    pub takes: Duration,
}

/// Vanilla's frames for a timer (stepping or placing only), empty without a grid.
pub fn timer_frames(world: &World) -> Vec<TimerFrame> {
    let Some(g) = world.get_resource::<FrameGrid>() else { return Vec::new() };
    g.at.iter().zip(&g.tt).map(|(&start, &tt)| TimerFrame { start, takes: start + Duration::from_secs_f64(half_step(tt)) }).collect()
}

/// The next frame after `now` while the grid lasts; `None` without one (free clock).
pub fn next_after(world: &World, now: Duration) -> Option<Duration> {
    stepping(world)?.next_after(now)
}

/// The frame `t` falls in (its start), while the grid lasts.
pub fn floor(world: &World, t: Duration) -> Option<Duration> {
    stepping(world)?.floor(t)
}

/// The frame vanilla ran at `Time.time` `time` (its step), while the grid lasts.
pub fn at_time(world: &World, time: f32) -> Option<Duration> {
    stepping(world)?.at_time(time)
}

/// Whether the step now is the frame of one of the `Time.time`s `times` (ascending), while the
/// grid lasts; a step between frames is none.
pub fn steps_frame_of(world: &World, times: &[f32]) -> Option<bool> {
    let g = stepping(world)?;
    let now = world.resource::<crate::sim::SimTime>().now;
    g.next_after(now)?;
    let reach = REACH.as_secs_f64();
    Some(g.time_of(now).is_some_and(|t| {
        let k = times.partition_point(|&x| f64::from(x) < t - reach);
        times.get(k).is_some_and(|&x| f64::from(x) <= t + reach)
    }))
}

/// Whether the step now is at or past vanilla's frame at `Time.time` `time`; `None` without a grid
/// (stepping or placing only).
pub fn reached(world: &World, time: f32) -> Option<bool> {
    let g = world.get_resource::<FrameGrid>()?;
    let now = world.resource::<crate::sim::SimTime>().now;
    Some((now + REACH).as_secs_f64() >= g.shift + f64::from(time))
}

/// Whether an invoke due at `due` (`Time.time`) runs this step: InvokeHandler tests `Time.time >= due` on
/// vanilla's frames only, so on the grid it waits for the step reaching the first frame whose f32
/// `Time.time` is at or past `due`; a free step between vanilla frames is too early. "Reaching" is
/// admission's test (`puppet::frame_started`), so a frame's pinned updates run before its late invokes.
/// Without a grid, or with no recorded frame before `due` (the window's opening), any step at or past `due`.
pub fn invoke_frame_reached(world: &World, due: f32) -> bool {
    let Some(g) = world.get_resource::<FrameGrid>() else { return true };
    let k = g.invoke_frame(due);
    match (k, g.at.get(k)) {
        (1.., Some(&f)) => crate::animal::puppet::frame_started(world, f),
        _ => true,
    }
}

/// Vanilla's `Time.time` `after` frames past the one an invoke due at `due` ran in (as
/// [`invoke_frame_reached`]); `None` without a grid, before its first frame or past its last.
pub fn invoke_frame_time(world: &World, due: f32, after: usize) -> Option<f32> {
    let g = world.get_resource::<FrameGrid>()?;
    let k = g.invoke_frame(due);
    (k >= 1).then(|| g.tt.get(k + after).copied()).flatten()
}

/// Sim seconds of vanilla's frame that runs an `Invoke(_, delay)` made now, in the frame begun last;
/// `None` without a grid, before its first frame or past its last.
pub fn invoke_at(world: &World, delay: f32) -> Option<f32> {
    let g = world.get_resource::<FrameGrid>()?;
    let now = world.resource::<crate::sim::SimTime>().now;
    let made = g.at.partition_point(|&a| a <= now + REACH).checked_sub(1)?;
    g.at.get(g.invoke_frame(g.tt[made] + delay)).map(Duration::as_secs_f32)
}

/// The `Time.time` of the stepping grid's frame at `now` (vanilla's f32), `None` off its frames.
pub fn time_of(world: &World, now: Duration) -> Option<f64> {
    stepping(world)?.time_of(now)
}

/// Whether a step at `now` is a split inside the stepping grid (a joining member's handshake,
/// replay `multi_drive::next_step`): no vanilla frame (`Sim::step` runs only the handshake).
pub fn split(world: &World, now: Duration) -> bool {
    let Some(g) = stepping(world) else { return false };
    g.at.first().is_some_and(|&a| now > a + REACH) && g.next_after(now).is_some() && g.time_of(now).is_none()
}

/// The `deltaTime` of a step at `now` (`Sim::step`): its frame's, when it is one whole.
pub fn dt_at(world: &World, now: Duration) -> Option<f32> {
    stepping(world)?.dt_at(world.resource::<crate::sim::SimTime>().now, now)
}

/// What is due in the frame stepped now: sim times before the grid's frame end, else at or
/// before now.
pub fn due_in_frame(world: &World) -> impl Fn(Duration) -> bool + use<> {
    let now = world.resource::<crate::sim::SimTime>().now;
    let end = frame_end(world);
    move |t| end.map_or(t <= now, |e| t < e)
}

/// How long the frame stepped now lasts: to the grid's next one, without a grid ours' free step.
pub fn frame_left(world: &World) -> Duration {
    let now = world.resource::<crate::sim::SimTime>().now;
    let end = world.get_resource::<FrameGrid>().and_then(|g| g.horizon(now));
    end.map_or_else(|| crate::sim::frame_period(world), |e| e.saturating_sub(now))
}

/// Where the frame stepped now ends on the stepping grid (what is due before it is this frame's).
pub fn frame_end(world: &World) -> Option<Duration> {
    stepping(world)?.horizon(world.resource::<crate::sim::SimTime>().now)
}
