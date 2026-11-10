//! The realtimes vanilla's RelationshipManager reads a few ulps after the recorded runs and saves
//! (tools/tap SeenClockTap: `seen` pairs on the `relations` runs, `set_seen`, `save_seen`).
//! Without the records every function here is `None` and callers keep their own clock.

use bevy_ecs::prelude::*;

use crate::gather::pins::SpawnPins;

/// How far a recorded `SetSeen` may be from ours, in `Time.time` seconds, and still be it.
const SET_SEEN_REACH: f32 = 1.0;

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
    let q = pins.clocks.set_seen.get_mut(&owner.to_string())?;
    let gap = |t: &crate::clocks::pins::Tick| t.tt.map_or(f32::INFINITY, |b| (f32::from_bits(b) - time).abs());
    let i = (0..q.len())
        .filter(|&i| q[i].other == Some(other) && gap(&q[i]) <= SET_SEEN_REACH)
        .min_by(|&a, &b| gap(&q[a]).total_cmp(&gap(&q[b])))?;
    q.remove(i)?.rt()
}
