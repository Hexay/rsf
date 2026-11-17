//! Each connected player's own update (BasePlayer.ServerUpdateParallel): a frame admits a player
//! once `lastPlayerTick + serverTickInterval` has passed, then pushes `lastPlayerTick` past now —
//! so every second interval (8 Hz at 16), at the player's own phase. An admitted player runs
//! UpdateSubscriptions (before the frame's positions), then flushes its SnapshotQueue and its
//! queue of `SendNetworkUpdate`s (`entity_updates`), then EnterGame, then its metabolism. A
//! `SendNetworkUpdate` waits in each viewer's queue until that viewer's update. A replay pins each
//! user's phase (`rsf.pins` `update_phases_by_user`); else the first update draws it, as vanilla's
//! does.

use bevy_ecs::prelude::*;

use super::groups::{Groups, Subscriber, SubscriberIndex};
use super::net_cached::with_query;
use super::network::{subscribers_in_order, update_subscriptions_of};
use super::player::{Player, flags, life};
use super::save::should_network_to;
use super::tiles::push_unique;
use super::{NetworkDirty, Networkable};
use crate::sim::SimTime;

const SITE: &str = "BasePlayer.GatherPlayersToUpdate";
/// A recorded send trails its frame's start by about this much.
const SEND_LAG: f64 = 0.002;

/// `BasePlayer.lastPlayerTick`, sim seconds; kept across a reconnect, as vanilla's field is.
/// `pinned`: set on the replay's pinned grid (an update before the pins' clock is not).
#[derive(Component, Debug)]
pub struct UpdateTick {
    last: f64,
    pinned: bool,
}

/// The players this frame admitted, from `gather_players_to_update` to `connected_players_update`.
#[derive(Resource, Debug, Default)]
pub struct Admitted(Vec<Entity>);

/// Vanilla redrew `lastPlayerTick` (idle over 100 intervals) since this player last entered the
/// game; a quicker reconnect keeps its grid, so only these rephase on entering.
#[derive(Component, Debug)]
struct TickReset;

/// port: BasePlayer.GatherPlayersToUpdate + BasePlayer.UpdateSubscriptions(indices) — every frame,
/// before the positions.
#[crate::probe::hit]
pub fn gather_players_to_update(world: &mut World) {
    let now = f64::from(world.resource::<SimTime>().seconds());
    let i = crate::config::ServerConfig::network_period(world.resource()).as_secs_f64();
    let mut admitted = Vec::new();
    for e in subscribers_in_order(world) {
        let segs = phases(world, e).map(<[_]>::to_vec);
        let on_clock = segs.is_some() && crate::populate::pinned::clock(world).is_some();
        let tick = world.get::<UpdateTick>(e).map(|t| (t.last, t.pinned));
        let mut last = tick.map_or(f64::NEG_INFINITY, |t| t.0);
        if on_clock && tick.is_some_and(|t| !t.1) {
            // Updated before the pins' clock (a window's rejoins): onto the grid from the first
            // point at most half an interval back.
            if let Some(g) = segs.as_deref().and_then(|s| grid_after(world, s, now - i / 2.0)) {
                last = g - i;
                world.entity_mut(e).insert(UpdateTick { last, pinned: true });
            }
        }
        if now < last + i {
            continue;
        }
        if last < now - 100.0 * i {
            world.entity_mut(e).insert(TickReset);
        }
        let last = match segs.as_deref().and_then(|s| grid_after(world, s, now + i / 2.0)) {
            Some(next) => next - i,
            None => {
                let mut l = last;
                if l < now - 100.0 * i {
                    // Pinned but before the pins' clock: no draw, so the replay's SimRng is untouched.
                    let r = if segs.is_some() { 0.0 } else { crate::rand::range(world, SITE, 0.0, i as f32) };
                    l = now - f64::from(r);
                }
                while l < now {
                    l += i;
                }
                l
            }
        };
        world.entity_mut(e).insert(UpdateTick { last, pinned: on_clock });
        admitted.push(e);
    }
    for &e in &admitted {
        update_subscriptions_of(world, e);
    }
    world.insert_resource(Admitted(admitted));
}

/// The pinned grid's first point after sim time `t`; `None` before the pins' clock. Vanilla's
/// next update is `(now + i, now + 2i]` on its grid, so `t = now + i/2` absorbs frame jitter and
/// a first update off the grid.
fn grid_after(world: &World, segs: &[[f64; 2]], t: f64) -> Option<f64> {
    let clock = crate::populate::pinned::clock(world)?;
    let now = f64::from(world.resource::<SimTime>().seconds());
    let i = crate::config::ServerConfig::network_period(world.resource()).as_secs_f64();
    // the phase at `t`, not now: a join's first update past `t` starts its new segment
    let at = clock + (t - now);
    let phase = segs.iter().rev().find(|s| s[0] <= at).or(segs.first())?[1];
    let (period, base) = (2.0 * i, now - clock + phase - SEND_LAG);
    let k = ((t - base) / period).floor() + 1.0;
    Some(base + k * period)
}

/// When this admission enters `e` into the game: the start of vanilla's update that did, pinned,
/// nearest `now`, sim seconds. Vanilla's join frame handles the Ready for ~0.1 s of realtime
/// before that update runs, and `lastPlayerTick` counts from it, ours at once; its next update is
/// the first grid point past that realtime plus one interval.
fn enter_game_at(world: &World, e: Entity, now: f64) -> Option<f64> {
    let p = world.get::<Player>(e)?;
    let clock = crate::populate::pinned::clock(world)?;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let at = |t: f64| now - clock + t - SEND_LAG;
    pins.notify
        .enter_games_of(p.userid)
        .iter()
        .map(|&t| at(t))
        .filter(|&t| t > now - 0.25 && t < now + 0.5)
        .min_by(|a, b| (a - now).abs().total_cmp(&(b - now).abs()))
}

/// After `e` entered the game in this update: its next update on the pinned grid, counted from
/// vanilla's realtime for this one ([`enter_game_at`]).
fn rephase_after_enter(world: &mut World, e: Entity) {
    if world.entity_mut(e).take::<TickReset>().is_none() {
        return;
    }
    let now = f64::from(world.resource::<SimTime>().seconds());
    let i = crate::config::ServerConfig::network_period(world.resource()).as_secs_f64();
    let Some(segs) = phases(world, e).map(<[_]>::to_vec) else { return };
    let (Some(clock), Some(r)) = (crate::populate::pinned::clock(world), enter_game_at(world, e, now)) else { return };
    // This session's segment starts at its FinishLoading, up to ~0.1 s after `r`: past `r + i`,
    // so the phase lookup would take the previous session's.
    let r_pins = r - now + clock + SEND_LAG;
    let from = segs.iter().position(|s| s[0] >= r_pins && s[0] <= r_pins + 0.25).unwrap_or(0);
    let Some(next) = grid_after(world, &segs[from..], r + i) else { return };
    tracing::debug!("join rephase of {e:?}: now {now:.4} enter-game update {r:.4} (pins {r_pins:.4}) segment {from}/{} next {next:.4}", segs.len());
    world.entity_mut(e).insert(UpdateTick { last: next - i, pinned: true });
}

/// Tests: `e`'s next update runs on the next frame (as a new player's first one).
#[cfg(test)]
pub fn make_due(world: &mut World, e: Entity) {
    world.entity_mut(e).remove::<UpdateTick>();
}

/// `e`'s pinned `[from, phase]` segments.
fn phases(world: &World, e: Entity) -> Option<&[[f64; 2]]> {
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    pins.update_phases.get(&world.get::<Player>(e)?.userid).map(Vec::as_slice)
}

/// port: BasePlayer.ConnectedPlayersUpdate (SendEntityUpdates, EnterGame, UpdateMetabolism) —
/// every frame, after the positions: dirty cupboards refresh their protected minutes (`Save`'s
/// `GetOrUpdateProtectedMinutes`), this frame's `SendNetworkUpdate`s join their viewers' queues,
/// then the admitted players' queues go out, a loaded one enters the game, and the alive ones in
/// game (not one entering it now) run their metabolism; then the in-game ones' collider refresh.
#[crate::probe::hit]
pub fn connected_players_update(world: &mut World) {
    crate::privilege::refresh_protected_minutes(world);
    queue_network_updates(world);
    let admitted = world.remove_resource::<Admitted>().unwrap_or_default().0;
    super::entity_updates::send_entity_updates(world, &admitted);
    let in_game: Vec<Entity> = admitted
        .iter()
        .copied()
        .filter(|&e| world.get::<Player>(e).is_some_and(|p| !p.has(flags::RECEIVING_SNAPSHOT)))
        .collect();
    let alive: Vec<Entity> =
        in_game.iter().copied().filter(|&e| world.get::<Player>(e).is_some_and(|p| p.lifestate == life::ALIVE)).collect();
    for &e in &admitted {
        let loading = |world: &World| world.get::<Player>(e).is_some_and(|p| p.has(flags::RECEIVING_SNAPSHOT));
        let was = loading(world);
        super::loading::enter_game_of(world, e);
        // A dead joiner enters again after its respawn: rephase only that second, alive entry.
        let alive = world.get::<Player>(e).is_some_and(|p| p.lifestate == life::ALIVE);
        if was && !loading(world) && alive {
            rephase_after_enter(world, e);
        }
    }
    crate::metabolism::update::update_metabolism(world, &alive);
    crate::modifiers::update_modifiers(world, &alive);
    for e in in_game {
        if super::colliders::refresh_due(world, e, false) {
            super::colliders::set_player_shape(world, e);
        }
    }
}

/// port: BaseNetworkable.SendNetworkUpdate → BasePlayer.QueueUpdate(Update) — each dirty entity's
/// network cache invalidated, then it joins the queue of every subscriber it `ShouldNetworkTo`, by
/// id.
#[crate::probe::hit]
pub fn queue_network_updates(world: &mut World) {
    let mut dirty: Vec<(Entity, u64, Option<u32>)> =
        with_query::<(Entity, &Networkable), With<NetworkDirty>, _>(world, |q, world| {
            q.iter(world).map(|(e, n)| (e, n.id.0, n.group)).collect()
        });
    dirty.sort_by_key(|&(_, id, _)| id);
    for (e, id, group) in dirty {
        world.entity_mut(e).remove::<NetworkDirty>();
        super::net_cache::invalidate(world, e);
        let Some(g) = group else { continue };
        let viewers: Vec<Entity> = {
            let index = &world.resource::<SubscriberIndex>().0;
            world.resource::<Groups>().subscribers(g).iter().filter_map(|c| index.get(c).copied()).collect()
        };
        for v in viewers {
            if !should_network_to(world, e, v) {
                continue;
            }
            if let Some(mut sub) = world.get_mut::<Subscriber>(v) {
                push_unique(&mut sub.update_queue, super::NetId(id));
            }
        }
    }
}
