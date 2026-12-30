use std::time::Duration;

use bevy_ecs::prelude::*;

/// Time since the sim started, as of the current step.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct SimTime {
    pub now: Duration,
    /// `Time.frameCount`: one frame per [`super::Sim::step`].
    pub frame: u64,
    /// `Time.deltaTime`: seconds since the previous step.
    pub delta: f32,
    /// Vanilla's f32 `Time.time` of the stepping frame grid's frame this step is (`clocks::grid::time_of`).
    pub grid_tt: Option<f32>,
    pub smooth: rsf_unity::time::SmoothDelta,
}

impl SimTime {
    /// `Time.maximumDeltaTime` (Bootstrap.Init_Config).
    pub const MAX_DELTA: f32 = 0.125;

    /// The next frame's `deltaTime`. Gotcha: `delta` itself isn't capped (clocks/fixed.rs).
    pub fn set_delta(&mut self, delta: f32) {
        self.delta = delta;
        self.smooth.advance(delta.min(Self::MAX_DELTA));
    }

    /// `Time.smoothDeltaTime`.
    pub fn smooth_delta(&self) -> f32 {
        self.smooth.seconds()
    }

    /// `max(deltaTime, smoothDeltaTime)`, the anti-hack slack's frame.
    pub fn slack_delta(&self) -> f32 {
        self.delta.max(self.smooth_delta())
    }

    /// `Time.time`-like seconds, what network times and timeouts use.
    pub fn seconds(&self) -> f32 {
        self.now.as_secs_f32()
    }
}

/// How far `realtimeSinceStartup` runs ahead of `Time.time` (the process ran before the first
/// frame, frames capped at `maximumDeltaTime`, a save read mid-frame): the boot clock's, unless a
/// replay pins vanilla's at its save.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct RealTimeSkew(pub f32);

/// The clocks the sim starts at (`rsf.clock`, `rsf.realclock`): a replay of a running server's
/// save starts at vanilla's `Time.time` and realtime of that save.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct BootClock {
    pub time: f64,
    pub real: f64,
}

/// `realtimeSinceStartup` at sim time `time`: vanilla's skew then when a replay pins its steps
/// (`clock_ticks.rt_steps`, frames after the start save's), else [`RealTimeSkew`].
pub fn real_time(world: &World, time: f32) -> f32 {
    time + real_skew(world, time)
}

/// `realtimeSinceStartup` − `Time.time` at sim time `time`, as [`real_time`] reads it.
pub fn real_skew(world: &World, time: f32) -> f32 {
    let steps = world.get_resource::<crate::gather::pins::SpawnPins>().map(|p| p.clocks.rt_steps.as_slice()).unwrap_or_default();
    skew_at(steps, world.get_resource::<RealTimeSkew>().map_or(0.0, |s| s.0), time)
}

/// [`real_skew`] over `steps` themselves, `before` the first: for a caller that took the clocks out of `SpawnPins`.
pub fn skew_at(steps: &[(u32, f32)], before: f32, time: f32) -> f32 {
    steps.partition_point(|&(t, _)| f32::from_bits(t) <= time).checked_sub(1).map_or(before, |k| steps[k].1)
}

/// `realtimeSinceStartup` as the frame at `time` began. Gotcha: a pinned skew was read late in its frame, after that
/// frame's commands (36 ms late where one finished a boat); a frame's start skew only grows, so it is the least from then on.
/// TODO(exact): the reader's own place in its frame; `WaterSystem.WaveTime` was never recorded.
pub fn frame_start_real_time(world: &World, time: f32) -> f32 {
    let steps = world.get_resource::<crate::gather::pins::SpawnPins>().map(|p| p.clocks.rt_steps.as_slice()).unwrap_or_default();
    let later = &steps[steps.partition_point(|&(t, _)| f32::from_bits(t) <= time)..];
    time + later.iter().fold(real_skew(world, time), |least, &(_, s)| least.min(s))
}

/// Pins the skew `realtimeSinceStartup` reads from now on (a replay's end save), past any steps.
pub fn pin_real_skew(world: &mut World, skew: f32) {
    world.insert_resource(RealTimeSkew(skew));
    let now = crate::determinism::start::time(world);
    if let Some(mut p) = world.get_resource_mut::<crate::gather::pins::SpawnPins>() {
        let steps = &mut p.clocks.rt_steps;
        if !steps.is_empty() {
            steps.retain(|&(t, _)| f32::from_bits(t) < now);
            steps.push((now.to_bits(), skew));
        }
    }
}

/// `Time.realtimeSinceStartup` now: at vanilla's `Time.time` (`determinism::start::time`). The one
/// port of it; `autoturret::realtime` is the separate `realtimeSinceStartupAsDouble`.
pub fn realtime(world: &World) -> f32 {
    real_time(world, crate::determinism::start::time(world))
}

/// `Time.unscaledTime`: the frame's realtime (tools/tap DetClock rewrites it to the same clock).
pub fn unscaled_time(world: &World) -> f32 {
    realtime(world)
}
