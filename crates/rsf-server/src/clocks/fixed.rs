//! Unity's fixed-step clock: each frame, before `Update`, `FixedUpdate` runs once per 1/16 s step
//! the frame's `Time.time` has reached (`while fixedTime + fixedDeltaTime <= time`), with
//! `Time.time` = that step's `fixedTime` inside it. Lockstep frames (1/32 s) reach one step every
//! second frame, exactly where the old `(time·16).fract() == 0` gate ran; a free clock (live
//! play, window replays) reaches one at the first frame past each grid point, where the old gate
//! almost never ran.

use bevy_ecs::prelude::*;

pub const FIXED_DT: f64 = 0.0625;

/// Gotcha: ours does not cap a frame's `Time.time` advance (`maximumDeltaTime`); after a longer
/// stall the clock skips to the grid instead of replaying every missed step.
const MAX_STEPS: usize = 8;

/// The next step's time, the steps due this frame, and the one running now (`start::time`).
#[derive(Resource, Debug, Default)]
pub struct FixedSteps {
    next: Option<f64>,
    due: Vec<f32>,
    pub(crate) now: Option<f32>,
    /// This frame's steps run before its messages.
    first: bool,
}

/// The grid's offset in `Time.time`: a replay's from its recording, else 0. Vanilla's is per process: Unity
/// steps at the asset's 1/32 s until `Bootstrap.RunDefaults` sets 1/16 s, after an even or odd number of steps.
fn phase(world: &World) -> f64 {
    crate::weapons::body_pins::recorded_phase(world).unwrap_or(0.0)
}

/// The last grid point before `now`; a `now` on the grid still has its step ahead.
pub fn grid_below(world: &World, now: f32) -> f32 {
    let phase = phase(world);
    (((f64::from(now) - phase) / FIXED_DT).ceil() * FIXED_DT + phase - FIXED_DT) as f32
}

/// The first grid point after `now`.
fn grid_above(now: f64, phase: f64) -> f64 {
    ((now - phase) / FIXED_DT).floor() * FIXED_DT + phase + FIXED_DT
}

/// `Time.time` of vanilla's frame before the one that ran this fixed step, from a replay's recorded frames: a long
/// frame leaves the step's last `Update` further back than ours' own. `None` live, and past either end of the record.
pub fn frame_before_step(world: &World) -> Option<f32> {
    let clocks = &world.get_resource::<crate::gather::pins::SpawnPins>()?.clocks;
    clocks.frame_origin?;
    let step = fixed_time(world);
    let k = clocks.frame_tts.partition_point(|&t| f32::from_bits(t) < step);
    clocks.frame_tts.get(k)?;
    clocks.frame_tts.get(k.checked_sub(1)?).map(|&t| f32::from_bits(t))
}

/// The first fixed step after the frame whose commands run now: that frame's own steps came before them.
/// Gotcha: ours' own order is [`order_steps`]'.
pub fn first_step_after_commands(world: &World) -> f32 {
    let frame = super::frames::frame_now(world).unwrap_or_else(|| crate::determinism::start::time(world));
    grid_above(f64::from(frame), phase(world)) as f32
}

/// At the frame's start: whether its fixed steps come before its messages, as in vanilla. So under lockstep, and in a
/// replay when the recorded frame those messages belong to had reached the step; else they came in the frame before it.
/// TODO(exact): a free clock without recorded frames runs its steps after the messages.
pub fn order_steps(world: &mut World) {
    let next = world.get_resource::<FixedSteps>().and_then(|s| s.next);
    let recorded = || super::frames::frame_now(world).zip(next).is_some_and(|(frame, step)| step <= f64::from(frame));
    let first = world.contains_resource::<crate::determinism::start::StartFrame>() || recorded();
    world.get_resource_or_insert_with(FixedSteps::default).first = first;
}

/// Run condition: [`order_steps`]' answer for this frame.
pub fn steps_first(s: Option<Res<FixedSteps>>) -> bool {
    s.is_some_and(|s| s.first)
}

/// Once per frame, before the fixed-update systems: the steps this frame reaches.
pub fn begin_frame(world: &mut World) {
    let now = f64::from(crate::determinism::start::time(world));
    let after_now = grid_above(now, phase(world));
    let mut s = world.get_resource_or_insert_with(FixedSteps::default);
    // a clock that went back (lockstep's start frame restarts `Time.time` at 0) restarts the grid; Unity's
    // `fixedTime` starts on the grid point at or below `time`, so a frame exactly on it runs no step
    let mut next = s.next.filter(|&n| n <= now + FIXED_DT).unwrap_or(after_now);
    s.due.clear();
    while next <= now {
        if s.due.len() == MAX_STEPS {
            next = after_now;
            break;
        }
        s.due.push(next as f32);
        next += FIXED_DT;
    }
    s.next = Some(next);
}

/// `Time.fixedTime`: the step running now, else the last step this clock reached (0 before one).
pub fn fixed_time(world: &World) -> f32 {
    let Some(s) = world.get_resource::<FixedSteps>() else { return 0.0 };
    s.now.or_else(|| s.next.map(|n| (n - FIXED_DT) as f32)).unwrap_or(0.0)
}

/// `Time.inFixedTimeStep`.
pub fn in_step(world: &World) -> bool {
    world.get_resource::<FixedSteps>().is_some_and(|s| s.now.is_some())
}

/// Sets (or clears) the step running now: a vector bench's call recorded inside vanilla's `FixedUpdate`.
pub fn set_step(world: &mut World, t: Option<f32>) {
    world.get_resource_or_insert_with(FixedSteps::default).now = t;
}

/// Sets (or clears) the clock's last step: a vector bench's recorded `Time.fixedTime`.
pub fn set_last_step(world: &mut World, t: Option<f32>) {
    world.get_resource_or_insert_with(FixedSteps::default).next = t.map(|t| f64::from(t) + FIXED_DT);
}

/// The last step at or before `time` on this clock's grid.
pub fn step_before(world: &World, time: f32) -> f32 {
    let phase = world.get_resource::<FixedSteps>().and_then(|s| s.next).map_or(0.0, |n| n.rem_euclid(FIXED_DT));
    (((f64::from(time) - phase) / FIXED_DT).floor() * FIXED_DT + phase) as f32
}

/// How many fixed steps are due this frame.
pub fn due_steps(world: &World) -> usize {
    world.get_resource::<FixedSteps>().map_or(0, |s| s.due.len())
}

/// Runs `step` once per fixed step due this frame, `Time.time` reading that step's time.
pub fn each_step(world: &mut World, mut step: impl FnMut(&mut World, f32)) {
    let due = world.get_resource::<FixedSteps>().map(|s| s.due.clone()).unwrap_or_default();
    for t in due {
        world.resource_mut::<FixedSteps>().now = Some(t);
        step(world, t);
        world.resource_mut::<FixedSteps>().now = None;
    }
}
