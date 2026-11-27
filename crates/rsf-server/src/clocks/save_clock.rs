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
    crate::entity::id_pins::vanilla_rows(world, id).then_some(())?;
    let q = world.get_resource::<SpawnPins>()?.clocks.save_rt.get(&id.to_string())?;
    nearest(q.iter(), time)?.rt()
}

/// [`save_realtime`] of a player: a replayed one by its SteamID, else by `id`.
pub fn player_save_realtime(world: &World, id: u64, userid: u64, time: f32) -> Option<f32> {
    let by_user = world.get_resource::<SpawnPins>()?.clocks.save_rt_user.get(&userid.to_string());
    by_user.and_then(|q| nearest(q.iter(), time)?.rt()).or_else(|| save_realtime(world, id, time))
}

/// Vanilla's `timeUntilLoadingExpires` as its save at `time` read it (SaveClockTap `until`): the
/// `RealTimeUntil`'s target and the realtime read, a few ulps after [`save_realtime`].
pub fn loading_read(world: &World, id: u64, userid: u64, time: f32) -> Option<(f32, f32)> {
    let c = &world.get_resource::<SpawnPins>()?.clocks;
    let t = c
        .until_user
        .get(&userid.to_string())
        .and_then(|q| nearest(q.iter(), time))
        .or_else(|| nearest(c.until.get(&id.to_string()).filter(|_| crate::entity::id_pins::vanilla_rows(world, id))?.iter(), time))?;
    Some((f32::from_bits(t.until?), t.rt()?))
}

/// The realtime a player's save at `time` reads `loadingTimeout` with: [`loading_read`]'s, else
/// [`player_save_realtime`].
pub fn loading_now(world: &World, id: u64, userid: u64, time: f32) -> Option<f32> {
    loading_read(world, id, userid, time).map(|r| r.1).or_else(|| player_save_realtime(world, id, userid, time))
}

/// The realtime each relation's `ToProto` read in vanilla's save at `time` of manager `id`, in
/// serialization order (SeenClockTap `save_seen`).
pub fn relation_reads(world: &World, id: u64, time: f32) -> Option<Vec<f32>> {
    crate::entity::id_pins::vanilla_rows(world, id).then_some(())?;
    let q = world.get_resource::<SpawnPins>()?.clocks.save_seen.get(&id.to_string())?;
    Some(nearest(q.iter(), time)?.rts.iter().map(|&b| f32::from_bits(b)).collect())
}

/// A `RealTimeUntil`'s rest `left`, loaded from the save at `from`, as the save at `to` writes it:
/// both ends on `rt`, the entity's own serialization realtime at a save.
pub fn real_until_left(rt: impl Fn(f32) -> Option<f32>, left: f32, from: f32, to: f32) -> Option<f32> {
    Some((left + rt(from)?) - rt(to)?)
}

/// How many of the recorded frames ran before vanilla's save at `time`.
pub fn frame_index(world: &World, time: f32) -> Option<usize> {
    let c = &world.get_resource::<SpawnPins>()?.clocks;
    nearest(c.save_rt.values().flatten(), time).and_then(|t| t.fi).map(|i| i as usize)
}

/// The `deltaTime` of each frame vanilla ran between its saves at `from` and `to`.
pub fn frames_between(world: &World, from: f32, to: f32) -> Option<Vec<f32>> {
    let (a, b) = (frame_index(world, from)?, frame_index(world, to)?);
    let c = &world.get_resource::<SpawnPins>()?.clocks;
    Some(c.frames.get(a..b)?.iter().map(|&d| f32::from_bits(d)).collect())
}

/// `v` after vanilla's `v += Time.deltaTime` in each frame between its saves at `from` and `to`.
pub fn frame_sum(world: &World, from: f32, to: f32, v: f32) -> Option<f32> {
    Some(frames_between(world, from, to)?.into_iter().fold(v, |acc, d| acc + d))
}
