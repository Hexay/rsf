//! Each connected player's own update (BasePlayer.ServerUpdateParallel): a frame admits a player
//! once `lastPlayerTick + serverTickInterval` has passed, then pushes `lastPlayerTick` past now —
//! so every second interval (8 Hz at 16), at the player's own phase. An admitted player runs
//! UpdateSubscriptions (before the frame's positions), then flushes its SnapshotQueue and its
//! queue of `SendNetworkUpdate`s (`entity_updates`), then EnterGame, then its metabolism. A
//! `SendNetworkUpdate` waits in each viewer's queue until that viewer's update. A replay pins each
//! user's phase (`rsf.pins` `update_phases_by_user`), or, from captures with the tap's `gather`
//! clock, the frames vanilla admitted it in (`update_frames_by_user`, exact: `pinned_frame`); else
//! the first update draws it, as vanilla's does.

use bevy_ecs::prelude::*;

use super::groups::Subscriber;
use super::net_cached::with_query;
use super::net_queue::group_viewers;
use super::network::{subscribers_in_order, update_subscriptions_of};
use super::player::{Player, flags, life};
use super::save::should_network_to;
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
        let (last, snapped) = gate_last(world, e, segs.as_deref(), now, i);
        if snapped {
            world.entity_mut(e).insert(UpdateTick { last, pinned: true });
        }
        // TODO(exact): a client packet without a tap frame stamp (derived frames, older captures) vanilla read in the update's frame can land after it.
        if now < last + i {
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

/// `e`'s `lastPlayerTick` for this step's gate, and whether it was just snapped: a player updated
/// before the pins' clock (a window's rejoins) goes onto the grid from the first point at most half
/// an interval back.
fn gate_last(world: &World, e: Entity, segs: Option<&[[f64; 2]]>, now: f64, i: f64) -> (f64, bool) {
    let on_clock = segs.is_some() && crate::populate::pinned::clock(world).is_some();
    let tick = world.get::<UpdateTick>(e).map(|t| (t.last, t.pinned));
    let last = tick.map_or(f64::NEG_INFINITY, |t| t.0);
    if on_clock
        && tick.is_some_and(|t| !t.1)
        && let Some(g) = segs.and_then(|s| grid_after(world, e, s, now - i / 2.0))
    {
        return (g - i, true);
    }
    (last, false)
}

/// Whether this step's gather admits `e` off pinned frames (the phase grid or the drawn phase),
/// read before it runs.
pub fn grid_admits_now(world: &World, e: Entity) -> bool {
    let now = f64::from(world.resource::<SimTime>().seconds());
    let i = crate::config::ServerConfig::network_period(world.resource()).as_secs_f64();
    now >= gate_last(world, e, phases(world, e), now, i).0 + i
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

/// Whether this step's gather admits `e` on its pinned update frames; `None` off them (see
/// [`pinned_frame`]).
pub fn pinned_admits_now(world: &World, e: Entity) -> Option<bool> {
    pinned_due(world, e).map(|(_, _, n)| n > 0)
}

/// The pinned grid's first point after sim time `t`; `None` before the pins' clock. The pinned
/// phase is already the admitting frames' start (tools/replay `phases.rs`), so no `SEND_LAG`. Vanilla's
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
    let (period, base) = (2.0 * i, now - clock + phase);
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
/// game (not one entering it now) run their metabolism; then the in-game ones' collider refresh
/// and, after all of those, their changed model states; then ServerUpdatePlayerTickMisc.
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
    super::hostility::update_hostility(world, &alive);
    super::player_stall::count_protection_down(world, &in_game);
    for &e in &in_game {
        if super::colliders::refresh_due(world, e, false) {
            let shape = super::colliders::PlayerShape::of_cached(world, e);
            super::colliders::set_player_shape(world, e, shape);
        }
    }
    for e in in_game {
        super::player_model::send_model_state(world, e, false);
    }
    super::player_model::server_update_player_tick_misc(world, &admitted);
}

/// port: BaseNetworkable.SendNetworkUpdate → BasePlayer.QueueUpdate(Update) — each dirty entity's
/// network cache invalidated, then it joins the queue of every subscriber it `ShouldNetworkTo` and
/// `net_queue::queue_at_call` didn't reach (no group yet at the call), by id; then its
/// `SendOnSendNetworkUpdate`, whose sends join the next pass.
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
            crate::vehicle::car_body_detach::on_send_network_update(world, e);
        }
    }
}

fn queue_update(world: &mut World, e: Entity, id: u64, group: Option<u32>) {
    let filled_after = super::net_cache::live(world, e).is_some();
    world.entity_mut(e).remove::<NetworkDirty>();
    super::rust_log::log_entry(world, e, super::rust_log::EntryType::Network, 3, &|| "SendNetworkUpdate".into());
    super::net_cache::invalidate_queued(world, e, filled_after);
    let Some(g) = group else { return };
    for v in group_viewers(world, g) {
        if !should_network_to(world, e, v) {
            continue;
        }
        if let Some(mut sub) = world.get_mut::<Subscriber>(v) {
            sub.update_queue.add(super::NetId(id));
        }
    }
}
