//! A replayed window's players' `UpdateNetworkGroup` invokes vanilla had pending at their join
//! (`rsf.pins` `group_invokes_by_user`, tools/replay group_invokes.rs): the save keeps no invokes.
//! And when each invoke ran (`group_switches_by_user`): its frame is vanilla's frame timing, so
//! the invoke fires before or after the player's update of that frame (vehicles-ramupdate user 5:
//! vanilla +5.019 s after the teleport, past the 19.031 update; ours +5.000, before it, and the
//! limited pass chain ran one update early).

use bevy_ecs::prelude::*;

use super::player::Player;
use super::network::PendingGroupUpdate;
use crate::gather::pins::SpawnPins;
use crate::sim::SimTime;

/// A pinned switch this close (s) to ours' due time is that invoke's run.
pub const GUARD: f32 = 0.05;

/// Whether `e`'s invoke due at `at` (sim s) runs now: on vanilla's recorded frames when the
/// capture has them (`clocks::frames::invoke_fire`), else at the pinned switch within [`GUARD`]
/// of `at` (the pin is used up), else at `at`.
pub fn invoke_due(world: &mut World, e: Entity, at: f32) -> bool {
    let now = world.resource::<SimTime>().seconds();
    if let Some(t) = crate::clocks::frames::invoke_fire(world, at, super::network::GROUP_UPDATE_DELAY) {
        return now >= t;
    }
    let Some((userid, k, t)) = pinned_switch(world, e, at) else { return now >= at };
    if now < t {
        return false;
    }
    if let Some(v) = world.resource_mut::<SpawnPins>().group_switches.get_mut(&userid) {
        v.remove(k);
    }
    tracing::debug!("group switch pin: user {userid} invoke due {at:.3} ran at pinned {t:.3}");
    true
}

/// The pinned switch nearest `at` within [`GUARD`], as (userid, index, sim s less the send lag).
fn pinned_switch(world: &World, e: Entity, at: f32) -> Option<(u64, usize, f32)> {
    let userid = world.get::<Player>(e)?.userid;
    let offset = f64::from(world.resource::<SimTime>().seconds()) - crate::populate::pinned::clock(world)?;
    let pins = world.get_resource::<SpawnPins>()?.group_switches.get(&userid)?;
    let lag = crate::populate::pinned::SEND_LAG;
    pins.iter()
        .enumerate()
        .map(|(k, &t)| (k, (t + offset) as f32 - lag))
        .filter(|&(_, t)| (t - at).abs() < GUARD)
        .min_by(|a, b| (a.1 - at).abs().total_cmp(&(b.1 - at).abs()))
        .map(|(k, t)| (userid, k, t))
}

/// From its pinned join on, a pinned player in game gets its pending invoke: queued before any of
/// ours (`isCallingUpdateNetworkGroup` blocked those), so the earlier run stands. Gotcha: not
/// before the join; a user's earlier session in the window owns the same player
/// (turret-hostile-s7: seeded at the start, its `calling` blocked every move's schedule).
pub fn seed(world: &mut World) {
    let Some(clock) = crate::populate::pinned::clock(world) else { return };
    if world.get_resource::<SpawnPins>().is_none_or(|p| p.group_invokes.is_empty()) {
        return;
    }
    let offset = f64::from(world.resource::<SimTime>().seconds()) - clock;
    let players: Vec<(Entity, u64)> = world.query::<(Entity, &Player)>().iter(world).filter(|(_, p)| p.owner.is_some()).map(|(e, p)| (e, p.userid)).collect();
    for (e, userid) in players {
        let mut pins = world.resource_mut::<SpawnPins>();
        let Some(sessions) = pins.group_invokes.get_mut(&userid) else { continue };
        let Some(&[_, t]) = sessions.first().filter(|p| p[0] <= clock) else { continue };
        sessions.remove(0);
        let at = (t + offset) as f32;
        let mut ent = world.entity_mut(e);
        match ent.get_mut::<PendingGroupUpdate>() {
            Some(mut p) => p.at = p.at.min(at),
            None => {
                ent.insert(PendingGroupUpdate { at, calling: true });
            }
        }
    }
}
