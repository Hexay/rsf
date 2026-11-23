//! Each connected player's own update (BasePlayer.ServerUpdateParallel): a frame admits a player
//! once `lastPlayerTick + serverTickInterval` has passed, then pushes `lastPlayerTick` past now —
//! so every second interval (8 Hz at 16), at the player's own phase. An admitted player runs
//! UpdateSubscriptions (before the frame's positions), then flushes its SnapshotQueue and its
//! queue of `SendNetworkUpdate`s (`entity_updates`), then EnterGame, then its metabolism. A
//! `SendNetworkUpdate` waits in each viewer's queue until that viewer's update. A replay pins each
//! user's phase (`rsf.pins` `update_phases_by_user`), or, from captures with the tap's `gather`
//! clock, the frames vanilla admitted it in (`update_frames_by_user`, exact: `pinned_frame`), or
//! without them the frames its flushes sent in (`update_flushes_by_user`: `reached`); else the
//! first update draws it, as vanilla's does.

use bevy_ecs::prelude::*;

use super::groups::{Groups, Subscriber, SubscriberIndex};
use super::net_cached::with_query;
use super::network::{subscribers_in_order, update_subscriptions_of};
use super::player::{Player, flags, life};
use super::save::should_network_to;
use super::{NetworkDirty, Networkable};
use crate::sim::SimTime;

const SITE: &str = "BasePlayer.GatherPlayersToUpdate";
/// A recorded send trails its frame's start by about this much.
const SEND_LAG: f64 = 0.002;
/// A pinned flush is within 3 ms of its chunk's phase (tools/replay `phases.rs`); one further from a
/// grid point is another phase segment's.
const FLUSH_NEAR: f64 = 0.004;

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

/// port: BasePlayer.GatherPlayersToUpdate — every frame,
/// before the positions.
/// port: BasePlayer.UpdateSubscriptions (indices)
#[crate::probe::hit]
pub fn gather_players_to_update(world: &mut World) {
    let now = f64::from(world.resource::<SimTime>().seconds());
    let i = crate::config::ServerConfig::network_period(world.resource()).as_secs_f64();
    let mut admitted = Vec::new();
    for e in subscribers_in_order(world) {
        super::attack::cache_desync(world, e);
        if let Some(admit) = pinned_frame(world, e) {
            if admit {
                world.entity_mut(e).insert(UpdateTick { last: now, pinned: true });
                admitted.push(e);
            }
            continue;
        }
        let segs = phases(world, e).map(<[_]>::to_vec);
        let on_clock = segs.is_some() && crate::populate::pinned::clock(world).is_some();
        let tick = world.get::<UpdateTick>(e).map(|t| (t.last, t.pinned));
        let mut last = tick.map_or(f64::NEG_INFINITY, |t| t.0);
        if on_clock && tick.is_some_and(|t| !t.1) {
            // Updated before the pins' clock (a window's rejoins): onto the grid from the first
            // point at most half an interval back.
            if let Some(g) = segs.as_deref().and_then(|s| grid_after(world, e, s, now - i / 2.0)) {
                last = g - i;
                world.entity_mut(e).insert(UpdateTick { last, pinned: true });
            }
        }
        if !reached(world, e, last + i) {
            continue;
        }
        let last = match segs.as_deref().and_then(|s| grid_after(world, e, s, now + i / 2.0)) {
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

/// Per userid, the index of its next pinned update frame not yet reached.
#[derive(Resource, Debug, Default)]
struct FrameCursor(std::collections::HashMap<u64, usize>);

/// The realtime gate (`realtimeSinceStartupAsDouble >= lastPlayerTick + serverTickInterval`) as
/// vanilla's frames recorded it: admitted at the first step reaching each frame vanilla admitted
/// it in (`rsf.pins` `update_frames_by_user`). `None` without them, without a frame grid, or past
/// the last: the phase grid stands in.
fn pinned_frame(world: &mut World, e: Entity) -> Option<bool> {
    let (user, at, n) = pinned_due(world, e)?;
    if n > 0 {
        world.get_resource_or_insert_with(FrameCursor::default).0.insert(user, at + n);
    }
    Some(n > 0)
}

/// `(userid, cursor, pinned frames reached now)` for [`pinned_frame`], without taking them.
fn pinned_due(world: &World, e: Entity) -> Option<(u64, usize, usize)> {
    let user = world.get::<Player>(e)?.userid;
    let at = world.get_resource::<FrameCursor>().and_then(|c| c.0.get(&user).copied()).unwrap_or(0);
    let frames = world.get_resource::<crate::gather::pins::SpawnPins>()?.update_frames.get(&user)?;
    let grid = world.get_resource::<crate::clocks::grid::FrameGrid>()?;
    frames.get(at)?;
    let started = |t: f32| grid.at_time(t).map_or(crate::clocks::grid::reached(world, t) == Some(true), |f| crate::animal::puppet::frame_started(world, f));
    Some((user, at, frames[at..].iter().take_while(|&&t| started(t)).count()))
}

/// Whether this step's gather admits `e`: on its pinned update frames (see [`pinned_frame`]), or
/// at a pinned flush ([`reached`]); `None` off both.
pub fn admits_now(world: &World, e: Entity) -> Option<bool> {
    if let Some((_, _, n)) = pinned_due(world, e) {
        return Some(n > 0);
    }
    let last = world.get::<UpdateTick>(e).filter(|t| t.pinned)?.last;
    let i = crate::config::ServerConfig::network_period(world.resource()).as_secs_f64();
    let f = flush_at(world, e, last + i)?;
    crate::animal::puppet::due(world, f).filter(|&due| due)
}

/// Whether the update due at phase-grid point `p` (sim seconds) runs now. The grid's phase is a
/// 10 s median, a frame or so off any one update; vanilla's realtime gate passed in the frame its
/// flush sent in, so with the pins' flushes (`update_flushes_by_user`) it runs at that flush's
/// step, the one its deliveries moved to (`puppet::flushes`); else at `p`.
fn reached(world: &World, e: Entity, p: f64) -> bool {
    match flush_at(world, e, p).and_then(|f| crate::animal::puppet::due(world, f)) {
        Some(due) => due,
        None => f64::from(world.resource::<SimTime>().seconds()) >= p,
    }
}

/// The step (pins' clock, `puppet::flushes::step_of`) of `e`'s pinned flush whose first send is
/// nearest phase-grid point `p` (sim seconds, `SEND_LAG` before the phase), within [`FLUSH_NEAR`].
fn flush_at(world: &World, e: Entity, p: f64) -> Option<f64> {
    if !p.is_finite() {
        return None;
    }
    let user = world.get::<Player>(e)?.userid;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let flushes = pins.update_flushes.get(&user)?;
    let clock = crate::populate::pinned::clock(world)?;
    let now = f64::from(world.resource::<SimTime>().seconds());
    let target = p - (now - clock) + SEND_LAG;
    let k = flushes.partition_point(|f| f[0] < target);
    let near = |k: usize| flushes.get(k).map(|f| f[0]).filter(|f| (f - target).abs() <= FLUSH_NEAR);
    let first = [k.checked_sub(1).and_then(near), near(k)].into_iter().flatten().min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))?;
    Some(crate::animal::puppet::flushes::step_of(pins, first))
}

/// The pinned grid's first point after sim time `t`; `None` before the pins' clock. Vanilla's
/// next update is `(now + i, now + 2i]` on its grid, so `t = now + i/2` absorbs frame jitter and
/// a first update off the grid. The phase is the segment's in effect now, or at `t` for a player
/// joining dead: a dead rejoin's segment starts at its first FinishLoading send, after the join
/// frame's own update looks ahead (inv3-pickupeat-s13). Measured: the 10 s drift segments
/// (metab2-posy-s24) and alive rejoins (netvis-reconnect user 1 join 6) must not.
fn grid_after(world: &World, e: Entity, segs: &[[f64; 2]], t: f64) -> Option<f64> {
    let clock = crate::populate::pinned::clock(world)?;
    let now = f64::from(world.resource::<SimTime>().seconds());
    let i = crate::config::ServerConfig::network_period(world.resource()).as_secs_f64();
    let joining = world.get::<Player>(e).is_some_and(|p| p.has(flags::RECEIVING_SNAPSHOT) && p.lifestate != life::ALIVE);
    let at = if joining { clock + (t - now) } else { clock };
    let phase = segs.iter().rev().find(|s| s[0] <= at).or(segs.first())?[1];
    let (period, base) = (2.0 * i, now - clock + phase - SEND_LAG);
    let k = ((t - base) / period).floor() + 1.0;
    Some(base + k * period)
}

/// Tests: `e`'s next update runs on the next frame (as a new player's first one).
pub fn make_due(world: &mut World, e: Entity) {
    world.entity_mut(e).remove::<UpdateTick>();
}

/// The subscription gate's tie (`since` = now − last pass − `entitybatchtime` within half an
/// update of 0) broken as vanilla's realtime broke it: whether a pinned pass ran at this update
/// (tools/replay `sub_passes.rs`): a pinned pass now runs it, one an update later defers it.
/// `None` off a tie, unpinned, or neither pinned: the plain gate.
/// Gotcha: pins only see passes that sent an Enter/Leave, so no pass now is no evidence of a skip.
pub fn pinned_tie(world: &World, e: Entity, since: f32) -> Option<bool> {
    let half = crate::config::ServerConfig::network_period(world.resource()).as_secs_f64();
    if f64::from(since).abs() >= half {
        return None;
    }
    let passes = world.get_resource::<crate::gather::pins::SpawnPins>()?.subscription_passes.get(&world.get::<Player>(e)?.userid)?;
    let clock = crate::populate::pinned::clock(world)?;
    let at = |at: f64| passes.iter().any(|&t| (t - SEND_LAG - at).abs() < half);
    if at(clock) {
        Some(true)
    } else if at(clock + 2.0 * half) {
        Some(false)
    } else {
        None
    }
}

/// The connected player of `userid` (the newest connection's).
pub fn viewer_of(world: &World, userid: u64) -> Option<Entity> {
    subscribers_in_order(world).into_iter().rfind(|&e| world.get::<Player>(e).is_some_and(|p| p.userid == userid))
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
    crate::animal::puppet::deliver_held(world);
    let admitted = world.remove_resource::<Admitted>().unwrap_or_default().0;
    crate::animal::puppet::count_flush_frame(world, &admitted);
    super::entity_updates::send_entity_updates(world, &admitted);
    crate::animal::puppet::deliver_after_flush(world);
    let in_game: Vec<Entity> = admitted
        .iter()
        .copied()
        .filter(|&e| world.get::<Player>(e).is_some_and(|p| !p.has(flags::RECEIVING_SNAPSHOT)))
        .collect();
    let alive: Vec<Entity> =
        in_game.iter().copied().filter(|&e| world.get::<Player>(e).is_some_and(|p| p.lifestate == life::ALIVE)).collect();
    for &e in &admitted {
        super::loading::enter_game_of(world, e);
    }
    crate::metabolism::pins::run_deferred(world);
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
/// id; then its `SendOnSendNetworkUpdate`, whose sends join the next pass.
#[crate::probe::hit]
pub fn queue_network_updates(world: &mut World) {
    loop {
        let mut dirty: Vec<(Entity, u64, Option<u32>)> =
            with_query::<(Entity, &Networkable), With<NetworkDirty>, _>(world, |q, world| {
                q.iter(world).map(|(e, n)| (e, n.id.0, n.group)).collect()
            });
        if dirty.is_empty() {
            return;
        }
        dirty.sort_by_key(|&(_, id, _)| id);
        for (e, id, group) in dirty {
            queue_update(world, e, id, group);
            crate::deployable::signs::frame_io::on_send_network_update(world, e);
        }
    }
}

fn queue_update(world: &mut World, e: Entity, id: u64, group: Option<u32>) {
    world.entity_mut(e).remove::<NetworkDirty>();
    super::net_cache::invalidate(world, e);
    let Some(g) = group else { return };
    let viewers: Vec<Entity> = {
        let index = &world.resource::<SubscriberIndex>().0;
        world.resource::<Groups>().subscribers(g).iter().filter_map(|c| index.get(c).copied()).collect()
    };
    for v in viewers {
        if !should_network_to(world, e, v) {
            continue;
        }
        if let Some(mut sub) = world.get_mut::<Subscriber>(v) {
            sub.update_queue.add(super::NetId(id));
        }
    }
}
