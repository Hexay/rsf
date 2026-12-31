//! Vanilla's frames between a replayed window's saves (`rsf.pins` `clock_ticks.frames`, tools/tap
//! SaveClockTap): what per-frame `x += Time.deltaTime` code adds on vanilla's frame cadence and
//! f32 roundings instead of ours. Without the records every function here is `None`.

use bevy_ecs::prelude::*;

use crate::gather::pins::SpawnPins;

/// The recorded frames, each as (the next frame's `Time.time`, its own `deltaTime`), and how far
/// they have been handed out.
#[derive(Resource, Debug, Default)]
pub struct VanillaFrames {
    frames: Vec<(f64, f32)>,
    next: usize,
    /// The last step's time and the range it handed out (every per-frame system of a step gets it).
    taken: Option<(f64, usize)>,
    /// How far [`take_started`] has handed out.
    started: Option<usize>,
}

impl VanillaFrames {
    /// Frame `k`'s `Time.time` is its run's `tt` plus the run's later dts; a frame counts once the
    /// next one began (ServerMgr.Update runs `Net.sv.Cycle` before `BasePlayer.ServerCycle`: a
    /// packet stamped inside frame k is handled before k's player update), shifted by the
    /// replay's packet delay (`frame_lag`) as the packets are.
    fn build(world: &World) -> Option<Self> {
        let c = &world.get_resource::<SpawnPins>()?.clocks;
        if c.frames.is_empty() || c.frame_runs.is_empty() {
            return None;
        }
        let rec = super::grid::recorded(c);
        let frames = (0..rec.len())
            .map(|k| (rec.get(k + 1).map_or(rec[k].0 + f64::from(rec[k].1), |r| r.0) + c.frame_lag, rec[k].1))
            .collect();
        let next = super::save_clock::frame_index(world, world.get_resource::<crate::persist::clocks::LoadedAt>()?.time)?;
        Some(Self { frames, next, taken: None, started: None })
    }
}

/// How far past now a frame's end may be and still count (half the replay's 1 ms packet delay).
const FRAME_REACH: f64 = 0.0005;

/// Vanilla's `Time.time` of the frame whose packets ours handles now: with `frame_origin`, on the
/// pins' clock (a window opens late by its save gap, docs/net/replay/STATEDIFF.md § World-state diff (Clocks), and packets
/// keep their offset from the origin), `None` while it is held; else the sim clock.
pub fn vanilla_now(world: &World) -> Option<f64> {
    let origin = world.get_resource::<SpawnPins>().and_then(|p| p.clocks.frame_origin);
    match origin {
        Some(o) => crate::populate::pinned::clock(world).map(|c| o + c),
        None => Some(world.resource::<crate::sim::SimTime>().now.as_secs_f64()),
    }
}

/// The recorded `Time.time` of the frame whose packets ours handles now; `None` without recorded frames.
pub fn frame_now(world: &World) -> Option<f32> {
    let c = &world.get_resource::<SpawnPins>()?.clocks;
    c.frame_origin?;
    let now = vanilla_now(world)? - c.frame_lag + FRAME_REACH;
    let k = c.frame_tts.partition_point(|&t| f64::from(f32::from_bits(t)) <= now);
    c.frame_tts.get(k.checked_sub(1)?).map(|&t| f32::from_bits(t))
}

/// The `deltaTime` of the frame whose packets ours handles now (not handed out yet: its player
/// update comes after them).
pub fn current(world: &World) -> Option<f32> {
    let f = world.get_resource::<VanillaFrames>()?;
    f.frames.get(f.next).map(|&(_, dt)| dt)
}

/// Where [`take_due`] stands against one frame: the `deltaTime`s not handed out yet through it, its own
/// included, or how many frames after it were handed out.
#[derive(Debug, Default, PartialEq)]
pub struct Through {
    pub pending: Vec<f32>,
    pub past: usize,
}

/// [`Through`] of the frame at `Time.time` `at`; `None` without recorded frames or past the last one.
pub fn through(world: &World, at: f32) -> Option<Through> {
    let f = world.get_resource::<VanillaFrames>()?;
    let lag = world.get_resource::<SpawnPins>()?.clocks.frame_lag;
    let k = f.frames.partition_point(|&(end, _)| end - lag <= f64::from(at) + FRAME_REACH);
    (k < f.frames.len()).then(|| Through {
        pending: f.frames.get(f.next..=k).map_or(Vec::new(), |r| r.iter().map(|&(_, dt)| dt).collect()),
        past: f.next.saturating_sub(k + 1),
    })
}

/// The `deltaTime`s of recorded frames not handed out yet that ran before vanilla's save at
/// `time` (sim seconds; the end save comes a save gap after the last packet's frame).
pub fn pending_before(world: &World, time: f32) -> Vec<f32> {
    let Some(f) = world.get_resource::<VanillaFrames>() else { return Vec::new() };
    let end = super::save_clock::frame_index(world, time).unwrap_or(0).min(f.frames.len());
    f.frames.get(f.next..end).map_or(Vec::new(), |r| r.iter().map(|&(_, dt)| dt).collect())
}

/// The `deltaTime`s of vanilla's frames whose player update falls before now (each step's
/// once, in order; the same to every caller of one step); `None` without recorded frames or once
/// past the last one.
pub fn take_due(world: &mut World) -> Option<Vec<f32>> {
    init(world);
    let now = world.resource::<crate::sim::SimTime>().now.as_secs_f64();
    let vanilla = vanilla_now(world);
    let mut f = world.resource_mut::<VanillaFrames>();
    if let Some((_, from)) = f.taken.filter(|&(at, _)| at == now) {
        return (from < f.frames.len()).then(|| f.frames[from..f.next].iter().map(|&(_, dt)| dt).collect());
    }
    if f.next >= f.frames.len() {
        f.taken = Some((now, f.next));
        return None;
    }
    let from = f.next;
    f.taken = Some((now, from));
    let Some(vanilla) = vanilla else { return Some(Vec::new()) };
    // Gotcha: a frame ends exactly when the next frame's packets land; the pins' clock is f32.
    while f.frames.get(f.next).is_some_and(|&(at, _)| at <= vanilla + FRAME_REACH) {
        f.next += 1;
    }
    Some(f.frames[from..f.next].iter().map(|&(_, dt)| dt).collect())
}

/// How many of the frames [`take_due`] hands out this step began after `Time.time` `at`.
pub fn due_after(world: &mut World, at: f32) -> Option<usize> {
    take_due(world)?;
    let lag = world.get_resource::<SpawnPins>()?.clocks.frame_lag;
    let f = world.get_resource::<VanillaFrames>()?;
    let due = f.frames.get(f.taken?.1..f.next)?;
    Some(due.iter().filter(|&&(end, dt)| end - lag - f64::from(dt) > f64::from(at) + FRAME_REACH).count())
}

/// The `deltaTime`s of vanilla's frames begun by now and not handed out yet, the one whose
/// packets ours handles now included (its `ServerCycle` runs after them); one caller, once per
/// step. `None` as [`take_due`].
pub fn take_started(world: &mut World) -> Option<Vec<f32>> {
    init(world);
    let vanilla = vanilla_now(world);
    let mut f = world.resource_mut::<VanillaFrames>();
    let from = f.started.unwrap_or(f.next);
    let ended = vanilla.map_or(from.saturating_sub(1), |v| f.frames.partition_point(|&(at, _)| at <= v + FRAME_REACH));
    if from >= f.frames.len() && ended >= f.frames.len() {
        return None;
    }
    let to = (ended + 1).min(f.frames.len()).max(from);
    f.started = Some(to);
    Some(f.frames[from..to].iter().map(|&(_, dt)| dt).collect())
}

/// Whether [`take_started`] handed out the frame whose packets ours handles now, in an earlier step.
pub fn running_taken(world: &World) -> bool {
    let (Some(f), Some(v)) = (world.get_resource::<VanillaFrames>(), vanilla_now(world)) else { return false };
    f.started.is_some_and(|to| to > f.frames.partition_point(|&(at, _)| at <= v + FRAME_REACH))
}

/// The `deltaTime`s [`take_started`] handed out and [`take_due`] not yet, from frame `done` on (the frames
/// whose player finalize ours runs this step), and the frame after them.
pub fn started_pending(world: &World, done: usize) -> (Vec<f32>, usize) {
    let Some(f) = world.get_resource::<VanillaFrames>() else { return (Vec::new(), done) };
    let to = f.started.unwrap_or(f.next).min(f.frames.len());
    let dts = f.frames.get(f.next.max(done)..to).map_or(Vec::new(), |r| r.iter().map(|&(_, dt)| dt).collect());
    (dts, to.max(done))
}

/// The first frame [`take_due`] has not handed out.
pub fn next_due(world: &World) -> usize {
    world.get_resource::<VanillaFrames>().map_or(0, |f| f.next)
}

fn init(world: &mut World) {
    if !world.contains_resource::<VanillaFrames>() {
        let f = VanillaFrames::build(world).unwrap_or_default();
        world.insert_resource(f);
    }
}
