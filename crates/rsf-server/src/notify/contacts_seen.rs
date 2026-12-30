//! Acquaintances by sight (`RelationshipManager.UpdateAcquaintancesFor`, run per player about
//! once a second by `BasePlayer.RelationshipUpdateQueue`) and `SetRelationship`'s mugshot
//! request (`CLIENT_DoMugshot`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::contacts::{Contacts, kind, manager};
use super::relationship_port::{cleanup_old_contacts, set_requesting_reputation_update};
use crate::entity::hierarchy_port::is_npc;
use crate::entity::bounds::{center_point, eyes_position, position, world_eye_position};
use crate::entity::guards::{VISIBLE_MASK, visible_specific_layers};
use crate::entity::close_connections::close_connections;
use crate::entity::network::subscribers_in_order;
use crate::combat::health_port::is_alive;
use crate::entity::player::{Player, life};
use crate::entity::player_flags::is_sleeping;
use crate::entity::Networkable;
use crate::math::Vec3;

/// `relationshipmanager.seendistance`.
pub(super) const SEEN_DISTANCE: f32 = 10.0;
/// `relationshipmanager.mugshotupdateinterval`.
const MUGSHOT_INTERVAL: f32 = 300.0;
/// `RelationshipUpdateQueue.RunJob`: a player waits this long between updates.
const UPDATE_EVERY: f32 = 1.0;
/// `BasePlayer.PlayerFlags.SafeZone`.
const SAFE_ZONE: i32 = 0x20000;
/// Acquaintance weight that stops further increments.
const WEIGHT_CAP: i32 = 60;

/// port: BasePlayer.RelationshipUpdateQueue.RunJob over `activePlayerList` — each player whose
/// last update is a second old updates with that age. Gotcha: the queue's 0.05 ms frame budget
/// is taken as fitting every player each frame.
// TODO: a player's `lastAcquaintanceUpdate` lives on its BasePlayer (a sleeper keeps it); here
// it is per connection run.
#[crate::probe::hit]
pub fn update_queue(world: &mut World) {
    world.get_resource_or_insert_with(Contacts::default);
    if let Some(runs) = crate::clocks::relation_runs(world) {
        return recorded_runs(world, runs);
    }
    let now = crate::determinism::start::time(world);
    let first = first_age(world, now);
    let realtime = crate::sim::real_time(world, now);
    for p in subscribers_in_order(world) {
        let last = world.resource::<Contacts>().last_update.get(&p).copied();
        let age = last.map_or(first, |t| now - t);
        if age < UPDATE_EVERY {
            continue;
        }
        // Gotcha: lockstep frames can land exactly 1 s apart (ceil = 1); vanilla's age is always
        // a little over (ceil = 2: weights climb 2 per update in its captures).
        update_acquaintances_for(world, p, age + 1e-3, realtime, None);
        world.resource_mut::<Contacts>().last_update.insert(p, now);
    }
}

/// A replay's recorded queue runs (ClockTap `relations`, else probe records): the queue's frame budget and each
/// player's phase are vanilla's; with its writes recorded (`seen`), who it saw and their
/// `lastSeenTime` are too (`pairs`), else its realtime.
fn recorded_runs(world: &mut World, runs: Vec<(u64, crate::clocks::pins::Tick)>) {
    let now = crate::determinism::start::time(world);
    let realtime = crate::sim::real_time(world, now);
    for (user, tick) in runs {
        let Some(dt) = tick.dt() else { continue };
        // a probe-recorded run (no `tt`) has no realtime: clocks::relation_probe_runs
        let rt = match tick.rt() {
            Some(rt) => rt,
            None if tick.tt.is_none() => realtime,
            None => continue,
        };
        if let Some(p) = connected(world, user) {
            update_acquaintances_for(world, p, dt, rt, tick.seen.then_some(&tick.pairs[..]));
        }
    }
}

fn connected(world: &World, user: u64) -> Option<Entity> {
    subscribers_in_order(world).into_iter().find(|&p| world.get::<Player>(p).is_some_and(|pl| pl.userid == user))
}

/// The age of a player's first update here. Unpinned: a fresh `TimeSince` counts from server
/// start. A replayed window: players in game when it opens (they rejoin while the pins' clock
/// is held) were updated a moment before; a later joiner's gap is taken as the window so far.
fn first_age(world: &World, now: f32) -> f32 {
    if !crate::populate::pinned::active(world) {
        return now;
    }
    crate::populate::pinned::clock(world).map_or(UPDATE_EVERY, |c| (c as f32).max(UPDATE_EVERY))
}

fn pos(world: &World, e: Entity) -> PVec3 {
    position(world, e).unwrap_or(PVec3::ZERO)
}

fn dist(a: PVec3, b: PVec3) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

/// port: RelationshipManager.UpdateAcquaintancesFor — players within `SEEN_DISTANCE` subscribed to
/// this player's cell (`GetCloseConnections`), alive and awake, get an entry and `lastSeenTime`; one this player
/// sees (occlusion cache, then `IsPlayerVisibleToUs`) gains `ceil(delta)` acquaintance weight
/// (none in a safe zone) up to `WEIGHT_CAP`. `now` = `realtimeSinceStartup`; `writes`, a replayed
/// run's recorded writes: who it saw (in that order) and vanilla's own read for each
/// (`contacts_clock::run_write`). Gotcha: join and wake timing differ in replays, so our range and
/// sleep checks would meet players seconds apart from vanilla.
#[crate::probe::hit]
fn update_acquaintances_for(world: &mut World, player: Entity, delta: f32, now: f32, writes: Option<&[[u64; 2]]>) {
    let Some((owner, supports)) = world.get::<Player>(player).map(|p| (p.userid, crate::occlusion::supports(p))) else {
        return;
    };
    world.resource_mut::<Contacts>().owner(owner);
    let here = pos(world, player);
    let id =|w: &World, e: Entity| w.get::<Networkable>(e).map_or(0, |n| n.id.0);
    let close: Vec<Entity> = match writes {
        Some(w) => w.iter().filter_map(|p| connected(world, p[0])).collect(),
        None => close_connections(world, Vec3::new(here.x, here.y, here.z), SEEN_DISTANCE)
            .into_iter()
            .filter(|&o| o != player && dist(here, pos(world, o)) <= SEEN_DISTANCE)
            .collect(),
    };
    for other in close {
        let Some((userid, name)) = world.get::<Player>(other).map(|p| (p.userid, p.name.clone())) else {
            continue;
        };
        let ok = is_alive(world, other) && !is_sleeping(world, other);
        if !ok && writes.is_none() {
            continue;
        }
        let r = world.resource_mut::<Contacts>().relation(owner, userid, Some(&name)).clone();
        world.resource_mut::<Contacts>().relation(owner, userid, None).last_seen =
            writes.and_then(|w| super::contacts_clock::run_write(w, userid)).unwrap_or(now);
        if r.kind != kind::NONE && r.kind != kind::ACQUAINTANCE {
            continue;
        }
        let seen = supports
            && crate::occlusion::cached_visibility(world, id(world, player), id(world, other))
            && player_visible_to_us(world, player, other);
        if !seen {
            continue;
        }
        let in_safe = |e| world.get::<Player>(e).is_some_and(|p| p.has(SAFE_ZONE));
        let n = if in_safe(player) || in_safe(other) { 0 } else { crate::math::mathf::ceil_to_int(delta) };
        if r.kind != kind::ACQUAINTANCE || (r.weight < WEIGHT_CAP && n > 0) {
            set_relationship(world, player, other, kind::ACQUAINTANCE, n, false);
        }
    }
}

/// port: RelationshipManager.SetRelationship — a type change restarts the weight; a mugshot is
/// asked for when none is stored (or it is stale), the other is alive, this player is calm (not
/// attacked for 10 s, not aiming), sees it, faces it and is within 100 m; then dirty. `send_immediate`: sent at once, not marked.
#[crate::probe::hit]
pub(super) fn set_relationship(world: &mut World, player: Entity, other_player: Entity, r#type: i32, weight: i32, send_immediate: bool) {
    let (Some(owner), Some(userid)) = (world.get::<Player>(player).map(|p| p.userid), world.get::<Player>(other_player).map(|p| p.userid))
    else {
        return;
    };
    if player == other_player || is_npc(world, player) || is_npc(world, other_player) {
        return;
    }
    world.get_resource_or_init::<Contacts>().owner(owner);
    set_requesting_reputation_update(world, other_player, true);
    // `lastSeenTime` and `lastMugshotTime` are realtime, not `Time.time`
    let now = crate::sim::real_time(world, crate::determinism::start::time(world));
    if !cleanup_old_contacts(world, owner, owner, kind::ACQUAINTANCE, now) {
        cleanup_old_contacts(world, owner, owner, kind::ENEMY, now);
    }
    super::contacts::get_relations(world, owner, userid);
    let r = {
        let mut c = world.resource_mut::<Contacts>();
        let r = c.relation(owner, userid, None);
        let changed = r.kind != r#type;
        if changed {
            r.weight = 0;
        }
        r.kind = r#type;
        r.weight = r.weight.saturating_add(weight);
        (changed, r.mugshot_crc, now - r.last_mugshot)
    };
    if (r.0 || r.1 == 0 || r.2 >= MUGSHOT_INTERVAL) && wants_mugshot(world, player, other_player) {
        let mut c = world.resource_mut::<Contacts>();
        let rel = c.relation(owner, userid, None);
        rel.awaiting_mugshot = true;
        rel.last_mugshot = now;
        if let Some(rm) = manager(world) {
            super::rpc_to_player(world, rm, player, "CLIENT_DoMugshot", userid.to_le_bytes().to_vec());
        }
    }
    if send_immediate {
        super::contacts::send_relationships_for(world, player);
    } else {
        world.resource_mut::<Contacts>().mark_dirty(player);
    }
}

/// SetRelationship's mugshot condition, traceable on its own (`+rsf.trace`).
#[crate::probe::hit(tag = "RelationshipManager.SetRelationship.WantsMugshot", vector = skip("ours' split of SetRelationship"))]
fn wants_mugshot(world: &World, player: Entity, other: Entity) -> bool {
    let alive = world.get::<Player>(other).is_some_and(|p| p.lifestate == life::ALIVE);
    let Some(p) = world.get::<Player>(player) else { return false };
    let calm = crate::combat::hurt::seconds_since_attacked(world, player) > 10.0 && !crate::emit::live::player::is_aiming(world, player);
    if !calm || !player_visible_to_us(world, player, other) {
        return false;
    }
    let (from, to) = (eyes_position(world, player), eyes_position(world, other));
    let d = to - from;
    let m = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
    let f = Vec3::forward_from_euler(p.view_angles);
    let facing = m > 0.0 && (f.x * d.x + f.y * d.y + f.z * d.z) / m >= 0.6;
    let (a, b) = (pos(world, player), pos(world, other));
    let flat = ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt();
    alive && flat < 100.0 && facing
}

/// port: BasePlayer.IsPlayerVisibleToUs(BasePlayer,Vector3,int) — `(other, Vector3.zero, mask)`: from our eyes to any of
/// the other's centre, feet or eyes, and back from any of them to our eyes.
#[crate::probe::hit]
fn player_visible_to_us(world: &World, player: Entity, other: Entity) -> bool {
    let eyes = world_eye_position(world, player);
    let points = [center_point(world, other), pos(world, other), eyes_position(world, other)];
    points.iter().any(|&t| visible_specific_layers(world, other, eyes, t, VISIBLE_MASK))
        && points.iter().any(|&f| visible_specific_layers(world, player, f, eyes, VISIBLE_MASK))
}
