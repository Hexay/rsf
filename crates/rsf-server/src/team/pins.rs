//! A replay's `rsf.pins` `team_updates_by_user`: when vanilla sent each member's
//! `CLIENT_ReceiveTeamInfo`. The `TeamUpdate` invoke's period is jittered by `Random.Range`
//! (3–5 s), so a replayed one runs at the recorded send in that range, when there is one.

use bevy_ecs::prelude::*;

use crate::entity::player::Player;
use crate::gather::pins::SpawnPins;
use crate::sim::SimTime;

/// `InvokeRandomized(TeamUpdate, 1f, 4f, 1f)`: a run lands 3–5 s after the last.
const MIN_GAP: f64 = 3.0;
const MAX_GAP: f64 = 5.0;
/// Frame stepping and send order around the range's ends.
const SLACK: f64 = 0.05;
/// A recorded send trails its frame's start by about this much.
const SEND_LAG: f64 = 0.002;

/// A replayed window's preconnected player rejoining: its pins' clock has not started yet.
pub fn is_window_rejoin(world: &World) -> bool {
    crate::populate::pinned::active(world)
        && world.get_resource::<SpawnPins>().is_some_and(|p| p.hold_clock)
        && crate::populate::pinned::clock(world).is_none()
}

/// `(pins' clock now, sim now, the player's recorded sends)`; `None` unpinned or before the clock.
fn recorded(world: &World, e: Entity) -> Option<(f64, f64, &[f64])> {
    let clock = crate::populate::pinned::clock(world)?;
    let userid = world.get::<Player>(e)?.userid;
    let sends = world.get_resource::<SpawnPins>()?.team_updates.get(&userid)?;
    Some((clock, f64::from(world.resource::<SimTime>().seconds()), sends))
}

/// The run after one at sim time `prev`: the first recorded send 3–5 s later, as sim time.
pub fn next_run(world: &World, e: Entity, prev: f32) -> Option<f32> {
    let (clock, now, sends) = recorded(world, e)?;
    let offset = now - clock;
    let from = f64::from(prev) - offset + MIN_GAP - SLACK;
    let to = f64::from(prev) - offset + MAX_GAP + SLACK;
    let i = sends.partition_point(|&t| t < from);
    sends.get(i).filter(|&&t| t <= to).map(|&t| (t + offset - SEND_LAG) as f32)
}

/// A rejoined window member's first run, once the pins' clock runs: its first recorded send
/// within one jittered period of the clock's start, else a period in.
pub fn first_run(world: &World, e: Entity) -> Option<f32> {
    let clock = crate::populate::pinned::clock(world)?;
    let now = f64::from(world.resource::<SimTime>().seconds());
    let offset = now - clock;
    let first = recorded(world, e)
        .and_then(|(_, _, s)| s.get(s.partition_point(|&t| t < clock)).copied())
        .filter(|&t| t <= clock + MAX_GAP + SLACK);
    Some((first.map_or(now + MIN_GAP + 1.0, |t| t + offset - SEND_LAG)) as f32)
}
