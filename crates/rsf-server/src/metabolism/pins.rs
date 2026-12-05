//! A replay's metabolism pins (`rsf.pins` `metabolism_ticks_by_user`, tools/replay
//! `probe_metabolism`; unprobed users `metabolism_rpc_ticks_by_user`, `metab_cadence`): when
//! vanilla's `BaseMetabolism.ServerUpdate` ran each user's tick.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::Metabolism;
use crate::entity::player::Player;

/// A pinned tick missed by more than this (ours not admitted then: dead, loading) is dropped.
const STALE: f64 = 1.0;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct MetabolismPins {
    /// Per userid (string keys: see `gather::pins::Full`): `[t, delta]`, pins' clock seconds.
    #[serde(default)]
    metabolism_ticks_by_user: HashMap<String, Vec<[f64; 2]>>,
    /// Per userid not probed: the online ticks read off its `UpdateMetabolism` sends (tools/replay
    /// `metab_cadence`), which miss ticks outside a send chain: see [`pinned_tick`].
    #[serde(default)]
    metabolism_rpc_ticks_by_user: HashMap<String, Vec<[f64; 2]>>,
    /// Per userid: vanilla's moving `UpdateEstimatedVelocity` calls, `(t, from, to, deltaTime)`
    /// (f32 bits, pins' clock), from its probe: see [`velocity_dt`].
    #[serde(default)]
    velocity_dts_by_user: HashMap<String, Vec<VelocityCall>>,
    /// Userids whose first `UpdateMetabolism` in the window was a delta: vanilla had sent their
    /// full snapshot before it (tools/replay `metab_cadence::sent_users`); see [`take_sent`].
    #[serde(default)]
    metabolism_sent_users: HashSet<String>,
}

/// In a replay, at `e`'s first EnterGame in the window: when vanilla had already sent its
/// metabolism, ours takes it as sent too. Vanilla marks a full snapshot only at `ServerInit` and
/// `RespawnAt`, and its player lived through the window's save: no full snapshot on a reconnect.
/// The loaded one is dirty from its `Reset` and would send `Save` on its first tick. Gotcha: the
/// changed-mask baselines become the loaded values, not vanilla's last-sent ones (unsaved), so an
/// attribute that drifted under 0.01 since its last send can flag a tick late.
pub fn take_sent(world: &mut World, e: Entity) {
    let Some(p) = world.get::<Player>(e) else { return };
    let (user, health) = (p.userid.to_string(), p.health);
    let taken = world.get_resource_mut::<crate::gather::pins::SpawnPins>().is_some_and(|mut p| p.metabolism.metabolism_sent_users.remove(&user));
    if !taken || world.get::<Metabolism>(e).is_none() {
        return;
    }
    let mut m = super::get_mut(world, e);
    m.needs_full_snapshot = false;
    m.dirty = false;
    m.sent_health = health;
    for a in m.all_mut() {
        a.last_value = a.value;
        a.last_great_fraction = a.great_fraction();
    }
}

/// `(t, from, to, deltaTime)`.
type VelocityCall = (f64, [u32; 3], [u32; 3], u32);

/// Within this of the pins' clock a probed call is the same tick's.
const VELOCITY_NEAR: f64 = 0.5;

/// In a replay: vanilla's `TickDeltaTime` for the tick path `from → to` of `e`'s user, when its
/// probe recorded that call. Gotcha: vanilla sums its own frames' dts between finalizes; a
/// capture without ClockTap `frames` leaves ours the stamps' spacing (±4 ms off, p5–p95), which
/// moves `estimatedSpeed2D` and the heartrate target (research/gatherfarm-handover.md).
pub fn velocity_dt(world: &World, e: Entity, from: [f32; 3], to: [f32; 3]) -> Option<f32> {
    let clock = crate::populate::pinned::clock(world)?;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let calls = pins.metabolism.velocity_dts_by_user.get(&world.get::<Player>(e)?.userid.to_string())?;
    let (from, to) = (from.map(f32::to_bits), to.map(f32::to_bits));
    let lo = calls.partition_point(|c| c.0 < clock - VELOCITY_NEAR);
    calls[lo..].iter().take_while(|c| c.0 <= clock + VELOCITY_NEAR).find(|c| c.1 == from && c.2 == to).map(|c| f32::from_bits(c.3))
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

/// A pinned tick taken ahead of its stamp waits for it (`None`), else runs now (`Some(delta)`);
/// `(clock, hour)`: the pins' clock and this frame's late TOD hour, which the wait keeps.
/// Gotcha: the pinned update grid runs ahead of the frame's stamps (`admission::SEND_LAG`), and
/// vanilla finalizes that frame's received ticks before its metabolism (`estimatedSpeed2D`), on
/// that frame's TOD (a later hour moved combat3-metabolism-s2's cold targets 7 of 108 ticks).
pub fn defer(m: &mut Metabolism, t: f64, delta: f32, (clock, hour): (f64, Option<f32>)) -> Option<f32> {
    if t <= clock {
        return Some(delta);
    }
    m.since_tick = 0.0;
    m.deferred = Some((t, delta));
    m.frame_hour = hour;
    None
}

/// Every frame, before the admitted players' metabolism: the deferred pinned ticks now due.
pub fn run_deferred(world: &mut World) {
    let Some(clock) = crate::populate::pinned::clock(world) else { return };
    let mut due: Vec<(Entity, f32)> = crate::entity::net_cached::with_query::<(Entity, &Metabolism), (), _>(world, |q, w| {
        q.iter(w).filter_map(|(e, m)| m.deferred.filter(|d| d.0 <= clock).map(|d| (e, d.1))).collect()
    });
    due.sort_unstable_by_key(|d| d.0);
    for (e, delta) in due {
        super::get_mut(world, e).deferred = None;
        super::update::run_tick(world, e, delta);
        super::get_mut(world, e).frame_hour = None;
        if world.get::<Player>(e).is_some_and(|p| p.owner.is_some()) {
            super::send::send_changes(world, e);
        }
    }
}

/// Before an RPC-read tick the own count holds this long: its cadence (17 admissions,
/// `update::update_metabolism`) less half an admission, so the count still runs a silent tick one
/// cadence after the last pinned one.
const RPC_HOLD: f64 = 2.125 - 0.0625;

/// In a replay whose pins hold `e`'s user (`None` otherwise): the latest pinned tick after `upto`
/// due by this per-player update (at most `half` ahead, at most `STALE` behind) as `(t, delta)`.
/// RPC-read ticks hold only `RPC_HOLD` before each pinned tick; elsewhere (a tick that sent
/// nothing, after a chain's last tick) the player's own count runs (`None`).
pub fn pinned_tick(world: &World, e: Entity, half: f32, upto: f64) -> Option<Option<(f64, f32)>> {
    let clock = crate::populate::pinned::clock(world)?;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let user = world.get::<Player>(e)?.userid.to_string();
    let (probed, ticks) = match pins.metabolism.metabolism_ticks_by_user.get(&user) {
        Some(ticks) => (true, ticks),
        None => (false, pins.metabolism.metabolism_rpc_ticks_by_user.get(&user)?),
    };
    let end = ticks.partition_point(|t| t[0] <= clock + f64::from(half));
    let due = ticks[..end].last().filter(|t| t[0] > upto && t[0] >= clock - STALE);
    if due.is_some() || probed || ticks.get(end).is_some_and(|t| t[0] - clock < RPC_HOLD) {
        return Some(due.map(|t| (t[0], t[1] as f32)));
    }
    None
}
