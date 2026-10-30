//! Each connected player's own update (BasePlayer.ServerUpdateParallel): a frame admits a player
//! once `lastPlayerTick + serverTickInterval` has passed, then pushes `lastPlayerTick` past now —
//! so every second interval (8 Hz at 16), at the player's own phase. An admitted player runs
//! UpdateSubscriptions (before the frame's positions), then flushes its SnapshotQueue and its
//! queue of `SendNetworkUpdate`s, then EnterGame. A `SendNetworkUpdate` waits in each viewer's
//! queue until that viewer's update. A replay pins each user's phase (`rsf.pins`
//! `update_phases_by_user`); else the first update draws it, as vanilla's does.

use std::collections::HashSet;

use bevy_ecs::prelude::*;

use super::groups::{Groups, Subscriber, SubscriberIndex};
use super::network::{subscribers_in_order, update_batch, update_subscriptions_of};
use super::player::Player;
use super::save::{send_snapshot, should_network_to};
use super::tiles::push_unique;
use super::{NetIndex, NetworkDirty, Networkable};
use crate::sim::SimTime;

const SITE: &str = "BasePlayer.GatherPlayersToUpdate";
/// A recorded send trails its frame's start by about this much.
const SEND_LAG: f64 = 0.002;

/// `BasePlayer.lastPlayerTick`, sim seconds; kept across a reconnect, as vanilla's field is.
#[derive(Component, Debug)]
pub struct UpdateTick {
    last: f64,
}

/// The players this frame admitted, from `gather_players_to_update` to `connected_players_update`.
#[derive(Resource, Debug, Default)]
pub struct Admitted(Vec<Entity>);

/// port: BasePlayer.GatherPlayersToUpdate + BasePlayer.UpdateSubscriptions(indices) — every frame,
/// before the positions.
pub fn gather_players_to_update(world: &mut World) {
    let now = f64::from(world.resource::<SimTime>().seconds());
    let i = crate::config::ServerConfig::network_period(world.resource()).as_secs_f64();
    let mut admitted = Vec::new();
    for e in subscribers_in_order(world) {
        let last = world.get::<UpdateTick>(e).map_or(f64::NEG_INFINITY, |t| t.last);
        if now < last + i {
            continue;
        }
        let segs = phases(world, e).map(<[_]>::to_vec);
        let last = match segs.as_deref().and_then(|s| pinned_next(world, s, now, i)) {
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
        world.entity_mut(e).insert(UpdateTick { last });
        admitted.push(e);
    }
    for &e in &admitted {
        update_subscriptions_of(world, e);
    }
    world.insert_resource(Admitted(admitted));
}

/// The pinned grid's next update: its first point more than half an interval ahead (vanilla's
/// next is `(now + i, now + 2i]` on its grid; the half absorbs frame jitter and a first update
/// off the grid).
fn pinned_next(world: &World, segs: &[[f64; 2]], now: f64, i: f64) -> Option<f64> {
    let clock = crate::populate::pinned::clock(world)?;
    let phase = segs.iter().rev().find(|s| s[0] <= clock).or(segs.first())?[1];
    let (period, base) = (2.0 * i, now - clock + phase - SEND_LAG);
    let k = ((now + i / 2.0 - base) / period).floor() + 1.0;
    Some(base + k * period)
}

/// `e`'s pinned `[from, phase]` segments.
fn phases(world: &World, e: Entity) -> Option<&[[f64; 2]]> {
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    pins.update_phases.get(&world.get::<Player>(e)?.userid).map(Vec::as_slice)
}

/// port: BasePlayer.ConnectedPlayersUpdate (SendEntityUpdates, EnterGame) — every frame, after
/// the positions: dirty cupboards refresh their protected minutes (`Save`'s
/// `GetOrUpdateProtectedMinutes`), this frame's `SendNetworkUpdate`s join their viewers' queues, then each admitted
/// player's queues go out and a loaded one enters the game.
pub fn connected_players_update(world: &mut World) {
    crate::privilege::refresh_protected_minutes(world);
    queue_network_updates(world);
    let admitted = world.remove_resource::<Admitted>().unwrap_or_default().0;
    for &e in &admitted {
        send_entity_updates(world, e);
    }
    for &e in &admitted {
        super::loading::enter_game_of(world, e);
    }
}

/// port: BaseNetworkable.SendNetworkUpdate → BasePlayer.QueueUpdate(Update) — each dirty entity
/// into the queue of every subscriber it `ShouldNetworkTo`, by id.
pub fn queue_network_updates(world: &mut World) {
    let mut dirty: Vec<(Entity, u64, Option<u32>)> = world
        .query_filtered::<(Entity, &Networkable), With<NetworkDirty>>()
        .iter(world)
        .map(|(e, n)| (e, n.id.0, n.group))
        .collect();
    dirty.sort_by_key(|&(_, id, _)| id);
    for (e, id, group) in dirty {
        world.entity_mut(e).remove::<NetworkDirty>();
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

/// port: BasePlayer.SendEntityUpdates (one player) — up to a batch of its SnapshotQueue, then of
/// its update queue; an entity in both goes once (`alreadyScheduledPairs`). A queued update goes
/// only while the player still watches the entity's group (`ShouldNetworkTo`).
fn send_entity_updates(world: &mut World, viewer: Entity) {
    let Some(batch) = world.get::<Player>(viewer).map(update_batch) else {
        return;
    };
    let Some(mut sub) = world.get_mut::<Subscriber>(viewer) else {
        return;
    };
    let n = batch.min(sub.snapshot_queue.len());
    let snapshots: Vec<_> = sub.snapshot_queue.drain(..n).collect();
    let n = batch.min(sub.update_queue.len());
    let updates: Vec<_> = sub.update_queue.drain(..n).collect();
    let mut sent = HashSet::new();
    for id in snapshots {
        if let Some(&target) = world.resource::<NetIndex>().0.get(&id) {
            sent.insert(id);
            send_snapshot(world, viewer, target);
        }
    }
    for id in updates {
        let Some(&target) = world.resource::<NetIndex>().0.get(&id) else { continue };
        let watched = world.get::<Networkable>(target).and_then(|n| n.group).is_some_and(|g| {
            world.get::<Subscriber>(viewer).is_some_and(|s| world.resource::<Groups>().subscribers(g).contains(&s.conn))
        });
        if watched && sent.insert(id) {
            send_snapshot(world, viewer, target);
        }
    }
}
