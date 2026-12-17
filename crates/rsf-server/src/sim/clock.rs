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
}

impl SimTime {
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
    match steps.partition_point(|&(t, _)| f32::from_bits(t) <= time) {
        0 => world.get_resource::<RealTimeSkew>().map_or(0.0, |s| s.0),
        k => steps[k - 1].1,
    }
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

/// `Time.realtimeSinceStartup` now: at vanilla's `Time.time` (`determinism::start::time`), plus the
/// stepping grid frame's realtime lead (`clocks::grid::real_lead`). The one port of it;
/// `autoturret::realtime` is the separate `realtimeSinceStartupAsDouble`.
pub fn realtime(world: &World) -> f32 {
    let lead = crate::clocks::grid::real_lead(world, world.resource::<SimTime>().now).unwrap_or(0.0);
    real_time(world, crate::determinism::start::time(world)) + lead
}

/// `Time.unscaledTime`: the frame's realtime (tools/tap DetClock rewrites it to the same clock).
pub fn unscaled_time(world: &World) -> f32 {
    realtime(world)
}
