//! The realtimes vanilla's RelationshipManager reads a few ulps after the recorded runs and saves
//! (tools/tap SeenClockTap: `seen` pairs on the `relations` runs, `set_seen`, `save_seen`, `send_seen`).
//! Without the records every function here is `None` and callers keep their own clock.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::clocks::pins::Tick;
use crate::gather::pins::SpawnPins;

/// How far a recorded `SetSeen` or send may be from ours, in `Time.time` seconds, and still be it.
const CALL_REACH: f32 = 1.0;

/// The realtime of each of `n` relations' `ToProto` in vanilla's save at `time` of manager `id`;
/// `None` unless it serialized as many.
pub fn save_reads(world: &World, id: u64, time: f32, n: usize) -> Option<Vec<f32>> {
    crate::clocks::save_clock::relation_reads(world, id, time).filter(|r| r.len() == n)
}

/// The `lastSeenTime` an acquaintance run wrote for `other` (its `pairs`).
pub fn run_write(pairs: &[[u64; 2]], other: u64) -> Option<f32> {
    pairs.iter().find(|p| p[0] == other).and_then(|p| u32::try_from(p[1]).ok()).map(f32::from_bits)
}

/// Takes vanilla's `SetSeen(owner, other)` write nearest `time` (`Time.time`).
pub fn take_set_seen(world: &mut World, owner: u64, other: u64, time: f32) -> Option<f32> {
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    take_nearest(pins.clocks.set_seen.get_mut(&owner.to_string())?, time, |t| t.other == Some(other))?.rt()
}

/// Takes the realtimes the `ToProto`s of vanilla's `SendRelationshipsFor(owner)` nearest `time` read, `n` of them.
pub fn take_send_reads(world: &mut World, owner: u64, time: f32, n: usize) -> Option<Vec<f32>> {
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    let t = take_nearest(pins.clocks.send_seen.get_mut(&owner.to_string())?, time, |t| t.rts.len() == n)?;
    Some(t.rts.iter().map(|&b| f32::from_bits(b)).collect())
}

fn take_nearest(q: &mut VecDeque<Tick>, time: f32, is: impl Fn(&Tick) -> bool) -> Option<Tick> {
    let gap = |t: &Tick| t.tt.map_or(f32::INFINITY, |b| (f32::from_bits(b) - time).abs());
    let i = (0..q.len()).filter(|&i| is(&q[i]) && gap(&q[i]) <= CALL_REACH).min_by(|&a, &b| gap(&q[a]).total_cmp(&gap(&q[b])))?;
    q.remove(i)
}
