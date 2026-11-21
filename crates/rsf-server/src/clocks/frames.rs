//! Vanilla's frames between a replayed window's saves (`rsf.pins` `clock_ticks.frames`, tools/tap
//! SaveClockTap): what per-frame `x += Time.deltaTime` code adds on vanilla's frame cadence and
//! f32 roundings instead of ours. Without the records every function here is `None`.

use std::ops::Range;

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
    /// How far [`take_started`] has handed out, per [`Started`] consumer.
    started: [Option<usize>; 2],
}

/// The consumers of [`take_started`], each with its own hand-out.
#[derive(Clone, Copy)]
pub enum Started {
    AntiHack,
    LifeStory,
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
        Some(Self { frames, next, taken: None, started: [None, Some(next)] })
    }
}

/// How far past now a frame's end may be and still count (half the replay's 1 ms packet delay).
const FRAME_REACH: f64 = 0.0005;

/// Vanilla's `Time.time` of the frame whose packets ours handles now: with `frame_origin`, on the
/// pins' clock (a window opens late by its save gap, docs/net/REPLAY.md § Clocks, and packets
/// keep their offset from the origin), `None` while it is held; else the sim clock.
pub fn vanilla_now(world: &World) -> Option<f64> {
    let origin = world.get_resource::<SpawnPins>().and_then(|p| p.clocks.frame_origin);
    match origin {
        Some(o) => crate::populate::pinned::clock(world).map(|c| o + c),
        None => Some(world.resource::<crate::sim::SimTime>().now.as_secs_f64()),
    }
}

/// The `deltaTime` of the frame whose packets ours handles now (not handed out yet: its player
/// update comes after them).
pub fn current(world: &World) -> Option<f32> {
    let f = world.get_resource::<VanillaFrames>()?;
    f.frames.get(f.next).map(|&(_, dt)| dt)
}

/// The `deltaTime`s of recorded frames from `from` (else what `by` has not handed out yet,
/// [`hand_out`]) that ran before vanilla's save at `time` (sim seconds; the end save comes a save
/// gap after the last packet's frame).
pub fn pending_before(world: &World, time: f32, by: Started, from: Option<usize>) -> Vec<f32> {
    let Some(f) = world.get_resource::<VanillaFrames>() else { return Vec::new() };
    let end = super::save_clock::frame_index(world, time).unwrap_or(0).min(f.frames.len());
    let from = from.or(f.started[by as usize]).unwrap_or(f.next);
    f.frames.get(from..end).map_or(Vec::new(), |r| r.iter().map(|&(_, dt)| dt).collect())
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

/// The `deltaTime`s of vanilla's frames `by` has not handed out yet that ended by now, plus with
/// `current` the one whose packets ours handles now (its `ServerCycle` runs after them); once per
/// step for each consumer. `None` as [`take_due`].
pub fn take_started(world: &mut World, by: Started, current: bool) -> Option<Vec<f32>> {
    let r = hand_out(world, by, current)?;
    Some(dts(world, r))
}

/// [`take_started`]'s frames as their index range.
pub fn hand_out(world: &mut World, by: Started, current: bool) -> Option<Range<usize>> {
    init(world);
    let vanilla = vanilla_now(world);
    let mut f = world.resource_mut::<VanillaFrames>();
    let from = f.started[by as usize].unwrap_or(f.next);
    let ended = vanilla.map_or(from.saturating_sub(1), |v| f.frames.partition_point(|&(at, _)| at <= v + FRAME_REACH));
    if from >= f.frames.len() && ended >= f.frames.len() {
        return None;
    }
    let to = (ended + usize::from(current)).min(f.frames.len()).max(from);
    f.started[by as usize] = Some(to);
    Some(from..to)
}

/// The `deltaTime`s of the recorded frames `r`.
pub fn dts(world: &World, r: Range<usize>) -> Vec<f32> {
    world.get_resource::<VanillaFrames>().and_then(|f| f.frames.get(r)).map_or(Vec::new(), |s| s.iter().map(|&(_, dt)| dt).collect())
}

/// The index of the recorded frame now falls in (every one before it ended); `None` without the
/// records or before the pins' clock runs.
pub fn current_index(world: &World) -> Option<usize> {
    let f = world.get_resource::<VanillaFrames>()?;
    let v = vanilla_now(world)?;
    Some(f.frames.partition_point(|&(at, _)| at <= v + FRAME_REACH))
}

fn init(world: &mut World) {
    if !world.contains_resource::<VanillaFrames>() {
        let f = VanillaFrames::build(world).unwrap_or_default();
        world.insert_resource(f);
    }
}
