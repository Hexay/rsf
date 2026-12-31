//! The occlusion pass, every frame and after each subscription update:
//! `BasePlayer.ServerUpdateOcclusionParallel` → `GatherPairs` → `OcclusionLineOfSight` →
//! `OcclusionSendUpdates` (BasePlayer.cs:13962-14560).

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;

use super::grid::Cell;
use super::trace::trace;
use super::{EYE_OFFSET, MIN_DISTANCE, Occlusion, OcclusionState, POLL_RATE, supports};
use crate::entity::groups::Subscriber;
use crate::entity::network::subscribers_in_order;
use crate::entity::player::{Player, flags};
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::net::ConnId;
use crate::sim::SimTime;

/// One occlusion-supporting player, as the pass sees it.
pub(super) struct Info {
    pub e: Entity,
    pub id: u64,
    group: Option<u32>,
    /// `net.connection`: `None` for a sleeper.
    pub conn: Option<ConnId>,
    sub: Option<Cell>,
    spectating: bool,
    admin: bool,
}

/// `BasePlayer.OcclusionLastSeenStatus`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Seen {
    None,
    Valid,
    Expired,
}

/// `BasePlayer.OcclusionPlayerPair`: indices into the pass's `Info` list.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pair {
    pub from: usize,
    pub to: usize,
    pub seen: Seen,
}

/// port: BasePlayer.ServerUpdateOcclusionParallel
#[crate::probe::hit]
pub fn update(world: &mut World) {
    if !world.get_resource::<Occlusion>().is_some_and(|o| o.convars.enabled) {
        return;
    }
    let now = world.resource::<SimTime>().seconds();
    let infos = recalculate_positions(world);
    let index: HashMap<Entity, usize> = infos.iter().enumerate().map(|(i, p)| (p.e, i)).collect();
    let observers: Vec<usize> = subscribers_in_order(world)
        .iter()
        .filter_map(|e| index.get(e).copied())
        .collect();
    {
        let mut occl = world.resource_mut::<Occlusion>();
        occl.frame.clear();
        occl.unoccluded.clear();
    }
    let (to_check, mut found) = gather_pairs(world, &infos, &observers, now);
    let mut lost = Vec::new();
    world.resource_scope(|_, mut occl: Mut<Occlusion>| {
        for pair in to_check {
            if line_of_sight(&mut occl, &infos[pair.from], &infos[pair.to]) {
                mark_visible(&mut occl, &infos, pair);
                found.push(pair);
            } else {
                lost.push(pair);
            }
        }
    });
    super::send::send_updates(world, &infos, &found, &lost, now);
}

/// `RecalculateOcclusionPositions` for connected players (eyes: position + 1.5 m); a sleeper
/// keeps the cell it had when it was last connected, or (loaded asleep) its position's —
/// `SetupGrid`'s pass over `allPlayerList`.
fn recalculate_positions(world: &mut World) -> Vec<Info> {
    let mut fresh = Vec::new();
    let mut infos: Vec<Info> = Vec::new();
    type Q = (Entity, &'static Networkable, &'static Player, &'static Transform, Option<&'static mut OcclusionState>);
    world.resource_scope(|world, occl: Mut<Occlusion>| crate::entity::net_cached::with_query::<Q, (), _>(world, |q, world| {
        for (e, net, p, tf, state) in q.iter_mut(world) {
            if !supports(p) {
                continue;
            }
            let p0 = tf.position;
            let eyes = Vec3::new(p0.x, p0.y + EYE_OFFSET, p0.z);
            let sub = match state {
                Some(mut s) => {
                    if p.owner.is_some() {
                        s.sub = occl.grid.sub_grid(eyes);
                    }
                    s.sub
                }
                None => {
                    let sub = occl.grid.sub_grid(eyes);
                    fresh.push((e, sub));
                    sub
                }
            };
            infos.push(Info {
                e,
                id: net.id.0,
                group: net.group,
                conn: p.owner,
                sub,
                spectating: p.has(flags::SPECTATING),
                admin: p.has(flags::IS_ADMIN) || p.has(flags::IS_DEVELOPER),
            });
        }
    }));
    for (e, sub) in fresh {
        world.entity_mut(e).insert(OcclusionState { sub, ..Default::default() });
    }
    infos.sort_by_key(|p| p.id);
    infos
}

/// port: BasePlayer.GatherPairs — for each observer, the players in groups it watches: a pair
/// seen within `POLL_RATE` stays visible untested, one that skips the test (close, outside the
/// grid, an observer that sees all) is found, the rest are tested. Players that left the
/// observer's view are forgotten (OcclusionLeavePlayersGroup).
#[crate::probe::hit]
fn gather_pairs(world: &mut World, infos: &[Info], observers: &[usize], now: f32) -> (Vec<Pair>, Vec<Pair>) {
    let convars = world.resource::<Occlusion>().convars.clone();
    let (mut to_check, mut found) = (Vec::new(), Vec::new());
    for &to in observers {
        let o = &infos[to];
        if let Some(c) = o.conn {
            world.resource_mut::<Occlusion>().unoccluded.entry(o.id).or_default().push(c);
        }
        if o.spectating {
            continue;
        }
        let subscribed = world.get::<Subscriber>(o.e).map_or(&[][..], |s| &s.subscribed[..]);
        let group: Vec<usize> = (0..infos.len())
            .filter(|&i| i != to && infos[i].group.is_some_and(|g| subscribed.contains(&g)))
            .collect();
        let Some(mut state) = world.get_mut::<OcclusionState>(o.e) else {
            continue;
        };
        state.forget_left(group.iter().map(|&i| infos[i].id).collect(), o.conn);
        let seen: Vec<Seen> = group
            .iter()
            .map(|&i| match state.last_seen.get(&infos[i].id) {
                Some(&t) if now - t < POLL_RATE => Seen::Valid,
                Some(_) => Seen::Expired,
                None => Seen::None,
            })
            .collect();
        // port: BasePlayer.ComputeObserverShouldSkipOcclusion (no computer stations, no deep sea)
        let observer_skips = convars.disable_los || (convars.admin_bypass && o.admin);
        let mut occl = world.resource_mut::<Occlusion>();
        for (&from, seen) in group.iter().zip(seen) {
            let f = &infos[from];
            let skip = if f.conn.is_some() {
                // port: BasePlayer.CustomShouldNetworkTo (a spectator is never networked)
                if f.spectating {
                    continue;
                }
                custom_should_skip(f.sub, o.sub) || observer_skips
            } else {
                convars.disable_sleeper_los
            };
            let pair = Pair { from, to, seen };
            if seen == Seen::Valid {
                mark_visible(&mut occl, infos, pair);
            } else if skip {
                mark_visible(&mut occl, infos, pair);
                found.push(pair);
            } else {
                to_check.push(pair);
            }
        }
    }
    (to_check, found)
}

impl OcclusionState {
    /// Forgets whoever left `group` since the last pass. A disconnect empties the group without that (OcclusionOnDisconnect), so
    /// what was seen before a rejoin is remembered.
    // TODO(exact): BasePlayer.OcclusionLeavePlayersGroup runs at each leave: one who left and came back between two passes is forgotten there, kept here
    fn forget_left(&mut self, group: HashSet<u64>, conn: Option<ConnId>) {
        let before = std::mem::replace(&mut self.group, group);
        if std::mem::replace(&mut self.conn, conn) == conn {
            self.last_seen.retain(|id, _| self.group.contains(id) || !before.contains(id));
        }
    }
}

/// port: BasePlayer.CustomShouldSkipServerOcclusion's distance half — either outside the grid,
/// or closer than `MIN_DISTANCE` cells.
#[crate::probe::hit]
fn custom_should_skip(from: Option<Cell>, to: Option<Cell>) -> bool {
    let (Some(a), Some(b)) = (from, to) else {
        return true;
    };
    (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>() < MIN_DISTANCE
}

/// port: BasePlayer.OcclusionLineOfSight(ReadOnlySpan, NativeArray) — no distance or
/// outside-the-grid guard here: a sleeper is always traced, from (0,0,0) when it has no cell.
#[crate::probe::hit]
fn line_of_sight(occl: &mut Occlusion, from: &Info, to: &Info) -> bool {
    let (a, b) = (from.sub.unwrap_or_default(), to.sub.unwrap_or_default());
    let limits = occl.convars.limits;
    occl.cached_los(a, b, |grid| !trace(grid, a, b, limits))
}

/// `OcclusionFrameCache.Add` and, for a connected `from`, `unoccludedSubscribers.Add`.
fn mark_visible(occl: &mut Occlusion, infos: &[Info], pair: Pair) {
    let (f, t) = (&infos[pair.from], &infos[pair.to]);
    occl.frame.insert((f.id, t.id));
    if f.conn.is_some()
        && let Some(c) = t.conn
    {
        occl.unoccluded.entry(f.id).or_default().push(c);
    }
}
