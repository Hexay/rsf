//! Clocks vanilla reads while it serializes (`rsf.pins` `clock_ticks` `save_rt` / `frames`, tools/tap
//! SaveClockTap). `GetSaveCache` snapshots `realtimeSinceStartup` per entity, ~50 ms apart over
//! one blocking save, where ours has one realtime per save; `HalloweenDungeon.Update` adds each
//! frame's f32 `Time.deltaTime`, where ours has the `Time.time` span. Without the records (live
//! play, older captures) every function here is `None` and callers keep their own clock.

use bevy_ecs::prelude::*;

use super::pins::Tick;
use crate::gather::pins::SpawnPins;

/// How far a recorded save's `Time.time` may be from ours and still be that save (a frame is ~4 ms).
const SAVE_REACH: f32 = 0.002;

fn nearest<'a>(ticks: impl Iterator<Item = &'a Tick>, time: f32) -> Option<&'a Tick> {
    ticks
        .filter_map(|t| Some(((f32::from_bits(t.tt?) - time).abs(), t)))
        .filter(|(d, _)| *d <= SAVE_REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, t)| t)
}

/// Vanilla's realtime when its save at `time` serialized entity `id`.
pub fn save_realtime(world: &World, id: u64, time: f32) -> Option<f32> {
    let q = world.get_resource::<SpawnPins>()?.clocks.save_rt.get(&id.to_string())?;
    nearest(q.iter(), time)?.rt()
}

/// A `RealTimeUntil`'s rest `left`, loaded from the save at `from`, as the save at `to` writes it:
/// both ends on `id`'s own serialization realtimes.
pub fn real_until_left(world: &World, id: u64, left: f32, from: f32, to: f32) -> Option<f32> {
    Some((left + save_realtime(world, id, from)?) - save_realtime(world, id, to)?)
}

/// `v` after vanilla's `v += Time.deltaTime` in each frame between its saves at `from` and `to`.
pub fn frame_sum(world: &World, from: f32, to: f32, v: f32) -> Option<f32> {
    let c = &world.get_resource::<SpawnPins>()?.clocks;
    let at = |time| nearest(c.save_rt.values().flatten(), time).and_then(|t| t.fi).map(|i| i as usize);
    let (a, b) = (at(from)?, at(to)?);
    Some(c.frames.get(a..b)?.iter().fold(v, |acc, &d| acc + f32::from_bits(d)))
}
