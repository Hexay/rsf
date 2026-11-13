//! Ours' frames on vanilla's recorded frame times (`rsf.pins` `clock_ticks.frames`, SaveClockTap),
//! opt-in (`+rsf.framegrid 1`): once a window opens, the sim steps once per vanilla frame at its `deltaTime` and nowhere
//! between, so a step added or dropped elsewhere moves no later frame. Packets, pinned events and
//! ours' own timers due between two frames run in the later one. Captures without frame records
//! (or past the last one) keep the free 240 fps clock. See docs/net/REPLAY.md § Frame grid.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::pins::ClockPins;
use crate::gather::pins::SpawnPins;

/// How far past a frame a packet or step may land and still be that frame (f32 `Time.time`
/// stamps; vanilla's shortest frames are ~3.9 ms).
pub const REACH: Duration = Duration::from_micros(500);

/// Each recorded frame as (its `Time.time`, its `deltaTime`): a run's first frame at its `tt`,
/// each later one the previous plus its own dt.
pub fn recorded(c: &ClockPins) -> Vec<(f64, f32)> {
    let dts: Vec<f32> = c.frames.iter().map(|&d| f32::from_bits(d)).collect();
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
    /// The packets' one-way delay: a frame's own events precede its step by this much.
    lag: Duration,
}

/// At the window's opening (`populate::pinned::start_clock`): the grid, when the capture
/// recorded its frames and the pins carry vanilla's clock origin.
pub fn start(world: &mut World) {
    if !world.resource::<crate::config::ServerConfig>().determ.frame_grid {
        return;
    }
    let Some(c) = world.get_resource::<SpawnPins>().map(|p| &p.clocks) else { return };
    let Some(origin) = c.frame_origin.filter(|_| !c.frames.is_empty()) else { return };
    let lag = c.frame_lag;
    let now = world.resource::<crate::sim::SimTime>().now;
    let open = now.as_secs_f64();
    let (at, dt): (Vec<Duration>, Vec<f32>) = recorded(c)
        .into_iter()
        .map(|(t, dt)| (open + t - origin + lag, dt))
        .filter(|&(s, _)| s > open)
        .map(|(s, dt)| (Duration::from_secs_f64(s), dt))
        .unzip();
    if at.is_empty() {
        return;
    }
    tracing::info!("frame grid: {} vanilla frames from {:.4}s", at.len(), at[0].as_secs_f64() - open);
    world.insert_resource(FrameGrid { at, dt, lag: Duration::from_secs_f64(lag) });
}

impl FrameGrid {
    /// The first frame after `now`, while the grid lasts.
    pub fn next_after(&self, now: Duration) -> Option<Duration> {
        self.at.get(self.at.partition_point(|&a| a <= now)).copied()
    }

    /// The last frame at or before `t`, while the grid lasts.
    pub fn floor(&self, t: Duration) -> Option<Duration> {
        let k = self.at.partition_point(|&a| a <= t);
        (k < self.at.len()).then(|| k.checked_sub(1).map(|j| self.at[j])).flatten()
    }

    /// The `deltaTime` of the frame `now` is on (within [`REACH`] after it), when the step before
    /// (`prev`) was the frame before it: a step between (a join's handshake) splits the frame.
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

/// The next frame after `now` while the grid lasts; `None` without one (free clock).
pub fn next_after(world: &World, now: Duration) -> Option<Duration> {
    world.get_resource::<FrameGrid>()?.next_after(now)
}

/// The frame `t` falls in (its start), while the grid lasts.
pub fn floor(world: &World, t: Duration) -> Option<Duration> {
    world.get_resource::<FrameGrid>()?.floor(t)
}

/// The `deltaTime` of a step at `now` (`Sim::step`): its frame's, when it is one whole.
pub fn dt_at(world: &World, now: Duration) -> Option<f32> {
    world.get_resource::<FrameGrid>()?.dt_at(world.resource::<crate::sim::SimTime>().now, now)
}

/// What is due in the frame stepped now: sim times before the grid's frame end, else at or
/// before now.
pub fn due_in_frame(world: &World) -> impl Fn(Duration) -> bool + use<> {
    let now = world.resource::<crate::sim::SimTime>().now;
    let end = world.get_resource::<FrameGrid>().and_then(|g| g.horizon(now));
    move |t| end.map_or(t <= now, |e| t < e)
}
