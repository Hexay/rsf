//! A replay's metabolism pins (`rsf.pins` `metabolism_ticks_by_user`, tools/replay
//! `probe_metabolism`): when vanilla's `BaseMetabolism.ServerUpdate` ran each user's tick.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::entity::player::Player;

/// A pinned tick missed by more than this (ours not admitted then: dead, loading) is dropped.
const STALE: f64 = 1.0;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct MetabolismPins {
    /// Per userid (string keys: see `gather::pins::Full`): `[t, delta]`, pins' clock seconds.
    #[serde(default)]
    metabolism_ticks_by_user: HashMap<String, Vec<[f64; 2]>>,
}

/// In a replay whose pins hold `e`'s user (`None` otherwise): the pinned ticks after `upto` that
/// are due now (at most `STALE` behind), as `(t, delta)`.
pub fn due_ticks(world: &World, e: Entity, upto: f64) -> Option<Vec<(f64, f32)>> {
    let clock = crate::populate::pinned::clock(world)?;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let user = world.get::<Player>(e)?.userid;
    let ticks = pins.metabolism.metabolism_ticks_by_user.get(&user.to_string())?;
    let end = ticks.partition_point(|t| t[0] <= clock);
    let fresh = ticks[..end].iter().filter(|t| t[0] > upto && t[0] >= clock - STALE);
    Some(fresh.map(|t| (t[0], t[1] as f32)).collect())
}

/// In a replay whose pins hold `e`'s user (`None` otherwise): the latest pinned tick after `upto`
/// due by this per-player update (at most `half` ahead, at most `STALE` behind) as `(t, delta)`.
pub fn pinned_tick(world: &World, e: Entity, half: f32, upto: f64) -> Option<Option<(f64, f32)>> {
    let clock = crate::populate::pinned::clock(world)?;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let user = world.get::<Player>(e)?.userid;
    let ticks = pins.metabolism.metabolism_ticks_by_user.get(&user.to_string())?;
    let end = ticks.partition_point(|t| t[0] <= clock + f64::from(half));
    let due = ticks[..end].last().filter(|t| t[0] > upto && t[0] >= clock - STALE);
    Some(due.map(|t| (t[0], t[1] as f32)))
}
