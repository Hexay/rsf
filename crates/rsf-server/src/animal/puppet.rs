//! Pinned animals (`rsf.pins` `animals`): each moves, plays and bites as the recording's did.
//! Vanilla's AI rolls with `UnityEngine.Random` and steers on a navmesh we do not have, so the
//! poses come from vanilla's stream; what they cause (group switches, the bite's damage) is ours.
//! Hidden = what no vanilla viewer could see: `limitNetworking` in Limbo, as vanilla parks such
//! entities, until its next pose.

use std::collections::{HashSet, VecDeque};
use std::time::Duration;

use bevy_ecs::prelude::*;

use super::chicken::{EggPin, spawn_egg};
use super::pins::{AnimalPin, BitePin, RpcPin, Step, hex};
use super::shadow::Track;
use crate::entity::groups::switch_group;
use crate::entity::inventory::UPDATED_ITEM_CONTAINER;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::regroup::grid_group;
use crate::entity::rpc::rpc_to_group;
use crate::entity::saved::LimitNetworking;
use crate::entity::visibility::LIMBO_GROUP;
use crate::entity::{NetworkDirty, Networkable, Transform, colliders};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::sim::SimTime;

mod enter;
pub mod late;
pub use enter::unhide_entering;

enum Event {
    Step(Step),
    Leave,
    Regroup(u32),
    /// A switch nobody received, before its first sighting: its recorded states lie seconds apart.
    Unseen(u32),
    Rpc(RpcPin),
    /// An NPC's later snapshot (`npc::apply_snapshot`); whether it sends itself (else its step does).
    Snap(String, bool),
    /// An NPC's grenade throw (`npc::throws`).
    Throw(Box<crate::npc::pins::ThrowPin>),
    /// A held child's first vanilla send: its limitNetworking ends (`UpdatedVisibleHolsteredItems`),
    /// in that send's frame (`tt`) once the grid is up.
    Show(Option<f32>),
    /// A held child's group slot ahead of its parent's from here, or behind it (`npc::set_ahead`).
    Ahead(bool),
}

struct Puppet {
    uid: u64,
    /// Time order.
    events: VecDeque<(f64, Event)>,
    /// Vanilla's frame (`Time.time`) of its first snapshot to anyone.
    first_tt: Option<f32>,
    /// It was posed at the start, or an event of it ran.
    begun: bool,
    /// `Time.time` its pinned death clip's wait ends (`super::death_clip`).
    death_due: Option<f64>,
}

#[derive(Resource, Default)]
pub struct Puppets {
    list: Vec<Puppet>,
    bites: VecDeque<BitePin>,
    eggs: VecDeque<EggPin>,
    /// This frame's due DoDamage pins, for [`land_late_bites`].
    late: Vec<BitePin>,
    spawns: VecDeque<late::Late>,
    /// The pins' clock origin: the first player's FinishLoading.
    start: Option<Duration>,
    /// `pin_to_frames` ran.
    framed: bool,
}

/// `BasePlayer.EnterGame` sent FinishLoading: the first one starts the pins' clock, unless the
/// replay holds it (`start_clock`).
pub fn on_enter_game(world: &mut World) {
    if world.get_resource::<SpawnPins>().is_some_and(|p| p.hold_clock) {
        return;
    }
    start_clock(world);
}

/// The pins' clock starts now (a replayed window opens: `populate::pinned::start_clock`).
pub fn start_clock(world: &mut World) {
    let now = world.resource::<SimTime>().now;
    if let Some(mut p) = world.get_resource_mut::<Puppets>() {
        p.start.get_or_insert(now);
    }
}

/// The pins' clock origin on the sim clock, once a window opened.
pub fn clock_start(world: &World) -> Option<Duration> {
    world.get_resource::<Puppets>()?.start
}

/// Whether the step now is at or past grid frame `frame` on the puppets' clock: the instant
/// `pin_to_frames`' steps on that frame fall due (`entity::admission` admits a pinned update then,
/// so the frame's deliveries and its flush share one step).
pub fn frame_started(world: &World, frame: Duration) -> bool {
    let now = world.resource::<SimTime>().now;
    match world.get_resource::<Puppets>().and_then(|p| p.start) {
        Some(start) => at(start, frame.saturating_sub(start).as_secs_f64()) <= now,
        None => frame <= now,
    }
}

/// Pin time `t` on the sim clock; the one conversion both `next_due` and `frame` use, so a
/// deadline it names is due when the loop steps to it.
fn at(start: Duration, t: f64) -> Duration {
    start + Duration::from_secs_f64(t.max(0.0))
}

fn vec3(a: [f32; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

/// Whether the pins drive net id `uid` from vanilla's wire stream (a viewer saw it).
pub fn is_puppet(world: &World, uid: u64) -> bool {
    world.get_resource::<Puppets>().is_some_and(|p| p.list.iter().any(|a| a.uid == uid))
}

/// Whether [`release`] would drop anything of `uid`'s.
pub fn holds(world: &World, uid: u64) -> bool {
    world.get_resource::<Puppets>().is_some_and(|p| p.list.iter().any(|a| a.uid == uid) || p.bites.iter().any(|b| b.attacker == uid))
}

/// Drops net id `uid`'s pins and bites (`rsf.ai.live`: an animal spawned inside the window, which
/// `init` could not see, gets a brain instead); whether it had any.
pub fn release(world: &mut World, uid: u64) -> bool {
    let Some(mut p) = world.get_resource_mut::<Puppets>() else { return false };
    let n = p.list.len();
    p.list.retain(|a| a.uid != uid);
    p.bites.retain(|b| b.attacker != uid);
    n != p.list.len()
}

/// Ours gives `uid` its loadout: the `UpdatedItemContainer`s vanilla sent in its spawn frame are dropped, later ones stay.
pub fn drop_spawn_containers(world: &mut World, uid: u64) {
    let Some(mut p) = world.get_resource_mut::<Puppets>() else { return };
    // Gotcha: an NPC can have two entries, its steps in the animal pin's, its RPCs in the NPC pin's.
    let first = p.list.iter().filter(|a| a.uid == uid).filter_map(|a| a.first_tt).min_by(f32::total_cmp);
    let Some(spawned) = first else { return };
    for a in p.list.iter_mut().filter(|a| a.uid == uid) {
        a.events.retain(|(_, ev)| !matches!(ev, Event::Rpc(r) if r.name == UPDATED_ITEM_CONTAINER && r.tt == Some(spawned)));
    }
}

fn entity(world: &World, uid: u64) -> Option<Entity> {
    crate::entity::id_pins::pinned_entity(world, uid)
}

/// Startup, after the pinned world and NPCs are placed: every pinned animal and NPC takes its pose
/// at the life's start, or hides (an NPC's children with it).
pub fn init(world: &mut World) {
    let Some((mut pins, npcs, throws)) = world.get_resource_mut::<SpawnPins>().map(|mut p| {
        (std::mem::take(&mut p.animals), std::mem::take(&mut p.npcs), std::mem::take(&mut p.npc_throws))
    }) else {
        return;
    };
    if world.resource::<crate::config::ServerConfig>().ai.live {
        // `rsf.ai.live`: ours' brains drive the animals they cover and land their bites; pinned
        // critters stay puppets (docs/server/ANIMALS.md § Pins)
        let live = |uid: u64| entity(world, uid).is_some_and(|e| crate::animal::brain::drives_pinned(world, e));
        let (n, b) = (pins.pins.len(), pins.bites.len());
        pins.pins.retain(|p| !live(p.uid));
        pins.bites.retain(|b| !live(b.attacker));
        tracing::info!("rsf.ai.live: {} of {n} animal pins and {} of {b} bites dropped", n - pins.pins.len(), b - pins.bites.len());
    }
    if pins.pins.is_empty() && npcs.is_empty() && pins.eggs.is_empty() {
        return;
    }
    late::dress(world, &npcs);
    let spawns = late::of(&npcs);
    let mut list = Vec::new();
    let roots = npcs.iter().filter(|n| n.parent == 0).map(|n| AnimalPin {
        uid: n.uid,
        start: n.start,
        ..Default::default()
    });
    // Only one born inside the window follows its unseen switches: the others wait hidden.
    pins.pins.iter_mut().filter(|p| entity(world, p.uid).is_some()).for_each(|p| p.unseen.clear());
    for p in pins.pins.iter().cloned().chain(roots) {
        if let Some(e) = entity(world, p.uid) {
            match &p.start {
                Some(s) => pose(world, e, s, false),
                None => hide(world, e),
            }
        }
    }
    // Gotcha: an NPC root's track repeats its animal pin's steps; stepped twice, each delivery went out twice.
    let animal_steps: HashSet<(u64, u64, u64)> =
        pins.pins.iter().flat_map(|p| p.track.iter().map(|s| (p.uid, s.t.to_bits(), s.viewer))).collect();
    list.extend(pins.pins.into_iter().map(|p| puppet(p, Vec::new())));
    let n = npcs.len();
    for mut p in npcs {
        // A root's state snapshot is its delivery step's: the step sends it.
        let delivered: Vec<f64> = p.track.iter().filter(|s| delivers(s)).map(|s| s.t).collect();
        p.track.retain(|s| !animal_steps.contains(&(p.uid, s.t.to_bits(), s.viewer)));
        let mut extra: Vec<(f64, Event)> =
            p.snaps.into_iter().map(|s| (s.t, Event::Snap(s.snapshot, !delivered.contains(&s.t)))).collect();
        extra.extend(throws.iter().filter(|t| t.thrower == p.uid).map(|t| (t.t, Event::Throw(Box::new(t.clone())))));
        extra.extend(p.first.map(|t| (t, Event::Show(p.first_tt))));
        extra.extend(p.ahead.iter().skip(1).map(|&(t, a)| (t, Event::Ahead(a))));
        let a = AnimalPin { uid: p.uid, start: p.start, track: p.track, leaves: p.leaves, regroups: p.regroups, rpcs: p.rpcs, ..Default::default() };
        list.push(puppet(a, extra));
    }
    for t in throws {
        list.push(puppet(AnimalPin { uid: t.uid, track: t.track, ..Default::default() }, Vec::new()));
    }
    let mut bites: Vec<BitePin> = pins.bites;
    bites.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut eggs = pins.eggs;
    eggs.sort_by(|a, b| a.t.total_cmp(&b.t));
    tracing::info!("pins: {} animals and npcs ({n} npc parts), {} bites, {} eggs", list.len(), bites.len(), eggs.len());
    let uids: Vec<u64> = list.iter().map(|p| p.uid).collect();
    super::shadow::init(world, &uids);
    world.insert_resource(Puppets { list, bites: bites.into(), eggs: eggs.into(), late: Vec::new(), spawns, start: None, framed: false });
    world.insert_resource(PuppetSends::default());
}

/// A snapshot step that is one viewer's delivery (`step`), not a SendNetworkUpdate to all.
fn delivers(s: &Step) -> bool {
    s.group.is_some() && s.viewer != 0
}

/// What `step` did with the pinned deliveries (`log_sends`, at shutdown).
#[derive(Resource, Debug, Default)]
pub struct PuppetSends {
    /// Sent ordered (vanilla serialized it, or ours' cache was not valid for a cached one).
    ordered: u32,
    /// Sent unordered from ours' valid cache, as vanilla's.
    cached: u32,
    /// Vanilla sent it cached, ours had to serialize (sent ordered; counted in `ordered` too).
    cached_but_serialized: u32,
    /// A joiner's join snapshot: pose only.
    join: u32,
    /// The pose put it in its viewer's SnapshotQueue (it entered a group the viewer sees): pose only.
    queued: u32,
    /// Its viewer not connected in ours: pose only.
    unconnected: u32,
    /// No viewer known: SendNetworkUpdate to all (the old path).
    unknown: u32,
    /// Spawn's own immediate send, which ours' spawn made: pose only.
    spawn: u32,
    /// Direct sends in a frame where ours also flushed that viewer (they go out first).
    flush_frame: u32,
    /// This frame's direct sends' viewers, for `flush_frame`.
    this_frame: Vec<(u64, Entity)>,
}

/// One line in server.log: the pinned deliveries' outcome counts.
pub fn log_sends(world: &World) {
    if let Some(s) = world.get_resource::<PuppetSends>() {
        tracing::info!(
            "puppet deliveries: ordered {} cached {} (cached-but-serialized {}) join-pose {} queued-pose {} unconnected {} unknown-viewer {} spawn-pose {} same-frame-as-flush {}",
            s.ordered, s.cached, s.cached_but_serialized, s.join, s.queued, s.unconnected, s.unknown, s.spawn, s.flush_frame
        );
    }
}

/// `connected_players_update`'s admitted viewers: the direct sends that shared their frame.
pub fn count_flush_frame(world: &mut World, admitted: &[Entity]) {
    let frame = world.resource::<SimTime>().frame;
    let Some(mut s) = world.get_resource_mut::<PuppetSends>() else { return };
    let n = s.this_frame.iter().filter(|(f, v)| *f == frame && admitted.contains(v)).count();
    s.flush_frame += n as u32;
    s.this_frame.retain(|(f, _)| *f == frame);
}

fn puppet(p: AnimalPin, mut events: Vec<(f64, Event)>) -> Puppet {
    let first_tt = p.track.iter().filter(|s| s.group.is_some()).min_by(|a, b| a.t.total_cmp(&b.t)).and_then(|s| s.tt);
    events.extend(p.track.into_iter().map(|s| (s.t, Event::Step(s))));
    events.extend(p.leaves.into_iter().map(|t| (t, Event::Leave)));
    events.extend(p.regroups.into_iter().map(|r| (r.t, Event::Regroup(r.group))));
    events.extend(p.unseen.into_iter().map(|r| (r.t, Event::Unseen(r.group))));
    events.extend(p.rpcs.into_iter().map(|r| (r.t, Event::Rpc(r))));
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    Puppet { uid: p.uid, events: events.into(), first_tt, begun: p.start.is_some(), death_due: None }
}

/// Puppet `uid`'s pinned death clip landed: its wait ends at `due`.
pub fn note_death(world: &mut World, uid: u64, due: f64) {
    if let Some(p) = world.resource_mut::<Puppets>().list.iter_mut().find(|p| p.uid == uid) {
        p.death_due = Some(due);
    }
}

pub fn death_due(world: &World, uid: u64) -> Option<f64> {
    world.get_resource::<Puppets>()?.list.iter().find(|p| p.uid == uid)?.death_due
}

/// When the next pinned event is due, as a loop deadline (`Sim::next_deadline`): vanilla's
/// server frames are finer than our Network rate. `EntityPosition` steps ride the next frame
/// instead (deadlines for them would multiply a replay's frames for traffic nothing compares).
pub fn next_due(world: &World) -> Option<Duration> {
    let p = world.get_resource::<Puppets>()?;
    let start = p.start?;
    // Gotcha: a regroup deadline splits frames (ballista-r10 probes 972→1106: same-frame RPCs reordered).
    let timed = |ev: &Event| !matches!(ev, Event::Regroup(_) | Event::Unseen(_) | Event::Step(Step { group: None, .. }));
    let fronts = p.list.iter().filter_map(|a| a.events.iter().find(|(_, ev)| timed(ev)).map(|(t, _)| *t));
    let t = fronts.chain(p.bites.front().map(|b| b.t)).chain(p.eggs.front().map(|e| e.t)).min_by(f64::total_cmp)?;
    Some(at(start, t))
}

/// Once vanilla's frame grid is up: each snapshot step with its send frame (`tt`) moves from its
/// stamp to that frame (the stamp is the write thread's, up to a frame or more after the send). Each queue is re-sorted
/// (stable): `next_due` and `frame` need time order, and a step's frame can precede the stamps
/// queued ahead of it.
fn pin_to_frames(world: &mut World, start: Duration) {
    let frames: Vec<Vec<Option<f64>>> = {
        let Some(p) = world.get_resource::<Puppets>().filter(|p| !p.framed) else { return };
        let Some(grid) = world.get_resource::<crate::clocks::grid::FrameGrid>() else { return };
        let on_grid = |ev: &Event| match ev {
            Event::Step(Step { tt: Some(tt), .. }) | Event::Show(Some(tt)) => grid.at_time(*tt).map(|f| f.saturating_sub(start).as_secs_f64()),
            _ => None,
        };
        p.list.iter().map(|a| a.events.iter().map(|(_, ev)| on_grid(ev)).collect()).collect()
    };
    let mut p = world.resource_mut::<Puppets>();
    p.framed = true;
    let (mut framed, mut moved) = (0, 0);
    for (a, frames) in p.list.iter_mut().zip(frames) {
        if frames.iter().all(Option::is_none) {
            continue;
        }
        let mut latest = f64::NEG_INFINITY;
        for ((t, _), f) in a.events.iter_mut().zip(frames) {
            if let Some(f) = f {
                framed += 1;
                moved += usize::from(f < latest);
                *t = f;
            }
            latest = latest.max(*t);
        }
        a.events.make_contiguous().sort_by(|x, y| x.0.total_cmp(&y.0));
    }
    tracing::info!("puppet frames: {framed} steps on their send frame, {moved} re-sorted ahead of earlier-stamped events");
}

/// Each frame (Inbound): the pinned events now due, in time order per animal, then the bites.
pub fn frame(world: &mut World) {
    let Some(start) = world.get_resource::<Puppets>().and_then(|p| p.start) else {
        return;
    };
    pin_to_frames(world, start);
    late::spawn_due(world, start);
    let in_frame = crate::clocks::grid::due_in_frame(world);
    let due_at = |t: f64| in_frame(at(start, t));
    let mut due: Vec<(f64, u64, Event)> = Vec::new();
    let mut bites = Vec::new();
    let mut eggs = Vec::new();
    {
        let mut p = world.resource_mut::<Puppets>();
        for a in &mut p.list {
            while a.events.front().is_some_and(|(t, _)| due_at(*t)) {
                let Some((t, ev)) = a.events.pop_front() else { break };
                a.begun |= !matches!(ev, Event::Unseen(_));
                due.push((sent_at(t, &ev), a.uid, ev));
            }
        }
        while p.bites.front().is_some_and(|b| due_at(b.t)) {
            bites.extend(p.bites.pop_front());
        }
        while p.eggs.front().is_some_and(|e| due_at(e.t)) {
            eggs.extend(p.eggs.pop_front());
        }
    }
    // A step due in this step (moved onto its frame or not) keeps its stamp: vanilla's send order.
    due.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, uid, ev) in due {
        let Some(e) = entity(world, uid) else { continue };
        match ev {
            Event::Step(s) => step(world, e, &s),
            Event::Leave => hide(world, e),
            Event::Regroup(g) | Event::Unseen(g) => regroup(world, e, g),
            Event::Rpc(r) => {
                rpc_to_group(world, e, r.name, hex(&r.args));
                super::death_clip::pinned(world, e, uid, &r);
            }
            Event::Snap(s, dirty) => crate::npc::apply_snapshot(world, e, &s, dirty),
            Event::Throw(t) => crate::npc::throws::throw(world, e, &t),
            Event::Show(_) => show_child(world, e),
            Event::Ahead(a) => crate::npc::set_ahead(world, e, a),
        }
    }
    let (eats, late): (Vec<BitePin>, Vec<BitePin>) = bites.into_iter().partition(|b| b.attacker == 0);
    world.resource_mut::<Puppets>().late.extend(late);
    for b in eats {
        super::bite::eat(world, &b);
    }
    for egg in eggs {
        spawn_egg(world, &egg);
    }
    super::shadow::frame(world, track);
}

/// An event's recorded time: a snapshot step's own stamp, else its queue time `t`.
fn sent_at(t: f64, ev: &Event) -> f64 {
    match ev {
        Event::Step(s) if s.group.is_some() => s.t,
        _ => t,
    }
}

/// The due DoDamage pins, in `InvokeHandler.LateUpdate`'s slot (see `brain::land_due_bites`);
/// `State_EatFood`'s corpse hurts stay in its tick. Gotcha: a bite lands at its own stamp, an inventory run
/// `frame_lag` after its: those vanilla ran before the bite go first (a death ends them).
pub fn land_late_bites(world: &mut World) {
    let late = world.get_resource_mut::<Puppets>().map(|mut p| std::mem::take(&mut p.late)).unwrap_or_default();
    let lag = world.get_resource::<SpawnPins>().map_or(0.0, |p| p.clocks.frame_lag);
    for b in late {
        if let Some(start) = clock_start(world) {
            crate::entity::inventory_tick::run_before(world, (start.as_secs_f64() + b.t + lag) as f32);
        }
        super::bite::bite(world, &b);
    }
}

/// `uid`'s track: spent once no pinned step is to come.
fn track(world: &World, uid: u64) -> Track {
    let Some(p) = world.get_resource::<Puppets>() else { return Track::Spent };
    let own = || p.list.iter().filter(|a| a.uid == uid);
    if !own().any(|a| a.events.iter().any(|(_, ev)| matches!(ev, Event::Step(_)))) {
        Track::Spent
    } else if own().any(|a| a.begun) {
        Track::Running
    } else {
        Track::Waiting
    }
}

fn count(world: &mut World, f: impl FnOnce(&mut PuppetSends)) {
    if let Some(mut s) = world.get_resource_mut::<PuppetSends>() {
        f(&mut s);
    }
}

/// A pinned step. A snapshot vanilla sent one viewer is vanilla's `SendAsSnapshot` to it, at its
/// stamp: queued updates, `SendNetworkUpdateImmediate`s (LivestockAnimal) and subscription sends
/// alike, so it goes to that viewer alone, now. A serialized (ordered) one had an invalidation
/// before it; a cached one goes unordered only if ours' cache is valid for that viewer
/// (BasePlayer.SendEntitySnapshots.NeedsSerialization), else ordered: a divergence that shows.
/// A joiner's join snapshot only poses (BasePlayer.SendSnapshots' SnapshotQueue, which ours' join
/// fills itself), as does one the pose's group switch queued for that viewer (Networkable.SwitchGroup
/// → OnNetworkSubscribersEnter: its update queue sends it) and one to a viewer ours has not
/// connected (QueueUpdate: `if (!IsConnected) return;`); an unknown viewer falls back to `pose`'s
/// SendNetworkUpdate to all.
fn step(world: &mut World, e: Entity, s: &Step) {
    if !delivers(s) {
        if s.group.is_some() {
            count(world, |c| c.unknown += 1);
        }
        return pose(world, e, s, true);
    }
    let spawning = spawn_step(world, e, s);
    pose(world, e, s, false);
    if spawning {
        // Gotcha: vanilla's spawn pose, set before Spawn serialized: no TransformChanged after the fill.
        crate::entity::net_cache::repose(world, e);
    }
    if s.join {
        return count(world, |c| c.join += 1);
    }
    let Some((v, conn, queued)) = crate::entity::admission::viewer_of(world, s.viewer).and_then(|v| {
        let sub = world.get::<crate::entity::groups::Subscriber>(v)?;
        let id = world.get::<Networkable>(e).map(|n| n.id);
        Some((v, sub.conn, id.is_some_and(|id| sub.snapshot_queue.contains(&id) || sub.update_queue.contains(&id))))
    }) else {
        return count(world, |c| c.unconnected += 1);
    };
    if spawn_sent(world, e, v, conn, s) {
        return count(world, |c| c.spawn += 1);
    }
    if flushed_in_frame(world, e, v) {
        if !s.cached {
            crate::entity::net_cache::invalidate(world, e);
        }
        return count(world, |c| c.queued += 1);
    }
    match crate::entity::admission::pinned_admits_now(world, v) {
        Some(true) => return world.get_resource_or_insert_with(HeldSteps::default).0.push((e, v, conn, s.cached)),
        // Off the viewer's update frames vanilla's send was no flush (SendNetworkUpdateImmediate,
        // a spawn): direct, whatever ours' queues hold.
        Some(false) => return deliver(world, e, v, conn, s.cached),
        // Gotcha: on the viewer's grid update the flush's subscriptions may queue `e` (entering its
        // group), which vanilla's send was; a direct send now would precede that flush's copy.
        None if crate::entity::admission::grid_admits_now(world, v) => {
            return world.get_resource_or_insert_with(HeldSteps::default).0.push((e, v, conn, s.cached));
        }
        None => {}
    }
    if queued {
        return count(world, |c| c.queued += 1);
    }
    deliver(world, e, v, conn, s.cached);
}

/// A serialized step of an in-window spawn on its first snapshot's frame, to a subscriber of its
/// group, while ours' cache is still valid: Spawn's `SendNetworkUpdateImmediate`
/// (BaseNetworkable.cs:803), which ours' spawn already sent that viewer. Vanilla serializes again
/// only after an invalidation, which ours' port makes too (the cache then fails and the step
/// delivers). The frame is vanilla's `Time.time`: ours splits a join's frame into several steps.
fn spawn_sent(world: &World, e: Entity, v: Entity, conn: crate::net::ConnId, s: &Step) -> bool {
    let Some(net) = world.get::<Networkable>(e) else { return false };
    let subscribed = net.group.is_some_and(|g| world.get::<crate::entity::groups::Subscriber>(v).is_some_and(|sub| sub.subscribed.contains(&g)));
    spawn_step(world, e, s) && subscribed && crate::entity::net_cache::cached_for(world, e, v, conn)
}

/// Whether `v`'s update flushed `e` at most [`FLUSH_SPREAD`] before this step: ours steps vanilla's
/// sends at their stamps, after the admitting step, so vanilla's flush copy (sent from worker
/// threads, stamps spread after the frame's start) is the one ours' flush sent (life-seconds-s2
/// conn 3, 26284–26305 at 58.370 s, else a direct copy follows it), as in [`deliver_held`].
fn flushed_in_frame(world: &World, e: Entity, v: Entity) -> bool {
    let now = world.resource::<SimTime>().now;
    let flushed = world.get::<crate::entity::groups::Subscriber>(v).and_then(|sub| sub.flushed.as_ref());
    flushed.is_some_and(|(at, sent)| now.saturating_sub(*at) <= FLUSH_SPREAD && sent.contains(&e))
}

/// Sends trail their admitting frame's start by 0–4 ms (research/subs-handover.md § Round 3).
const FLUSH_SPREAD: Duration = Duration::from_millis(4);

/// A serialized step on an in-window spawn's first snapshot frame.
fn spawn_step(world: &World, e: Entity, s: &Step) -> bool {
    let Some(net) = world.get::<Networkable>(e) else { return false };
    let first_tt = world.get_resource::<Puppets>().and_then(|p| p.list.iter().find(|a| a.uid == net.id.0)?.first_tt);
    let born_before = || super::shadow::born(world, net.id.0).is_some_and(|b| s.tt.is_some_and(|tt| b.tt < tt));
    !s.cached && net.creation_frame != 0 && s.tt.is_some() && s.tt == first_tt && !born_before()
}

/// Deliveries to a viewer whose pinned update runs this frame, held for [`deliver_held`].
#[derive(Resource, Debug, Default)]
struct HeldSteps(Vec<(Entity, Entity, crate::net::ConnId, bool)>);

/// Held steps ours' queues lacked, for [`deliver_after_flush`].
#[derive(Resource, Debug, Default)]
struct AfterFlush(Vec<(Entity, Entity, crate::net::ConnId, bool)>);

/// A held step, once the frame's subscriptions and `SendNetworkUpdate`s have queued. One ours'
/// viewer queues hold is that update's SendEntityUpdates copy (BasePlayer.cs:15774-15775
/// UpdateSubscriptions, then 10938 ConnectedPlayersUpdate): pose only, the cache dropped if vanilla
/// serialized it. Else it was the frame's direct send, after the flush ([`deliver_after_flush`]).
/// A step whose descendants ours queued for that viewer roots their chain in that flush (vanilla
/// sends it first, the chain ordered when any of it serializes: gather8-auto-s1 29007 → 29012 →
/// 29180 at sf 72453, the children from cache): sent now, as that chain.
pub fn deliver_held(world: &mut World) {
    let Some(HeldSteps(held)) = world.remove_resource::<HeldSteps>() else { return };
    let mut after = Vec::new();
    for (e, v, conn, cached) in held {
        if deliver_chain(world, e, v, cached) {
            continue;
        }
        let id = world.get::<Networkable>(e).map(|n| n.id);
        let queued = world
            .get::<crate::entity::groups::Subscriber>(v)
            .zip(id)
            .is_some_and(|(sub, id)| sub.snapshot_queue.contains(&id) || sub.update_queue.contains(&id));
        if !queued {
            after.push((e, v, conn, cached));
            continue;
        }
        if !cached {
            crate::entity::net_cache::invalidate(world, e);
        }
        count(world, |c| c.queued += 1);
    }
    world.insert_resource(AfterFlush(after));
}

/// `deliver_held`'s chain case: false (nothing sent) when no descendant of `e` is queued for `v`.
fn deliver_chain(world: &mut World, e: Entity, v: Entity, cached: bool) -> bool {
    let kids = crate::entity::entity_updates::take_queued_descendants(world, v, e);
    if kids.is_empty() {
        return false;
    }
    if let (Some(id), Some(mut sub)) = (world.get::<Networkable>(e).map(|n| n.id), world.get_mut::<crate::entity::groups::Subscriber>(v)) {
        sub.snapshot_queue.remove(id);
        sub.update_queue.remove(id);
    }
    if !cached {
        crate::entity::net_cache::invalidate(world, e);
    }
    let chain: Vec<Entity> = std::iter::once(e).chain(kids).collect();
    let ordered = crate::entity::entity_updates::chain_ordered(world, v, &chain);
    for t in chain {
        crate::entity::save::send_as_snapshot(world, v, t, ordered);
    }
    count(world, |c| if ordered { c.ordered += 1 } else { c.cached += 1 });
    true
}

/// The held steps no queue held, sent once the flush went out: vanilla's direct sends in an update
/// frame follow its SendEntityUpdates (clans-roles-s18 12664 last in each of its viewer's frames).
pub fn deliver_after_flush(world: &mut World) {
    let Some(AfterFlush(after)) = world.remove_resource::<AfterFlush>() else { return };
    for (e, v, conn, cached) in after {
        deliver(world, e, v, conn, cached);
    }
}

/// `step`'s direct send to `v`.
fn deliver(world: &mut World, e: Entity, v: Entity, conn: crate::net::ConnId, cached: bool) {
    if !cached {
        crate::entity::net_cache::invalidate(world, e);
    }
    let ordered = !crate::entity::net_cache::cached_for(world, e, v, conn);
    crate::entity::save::send_as_snapshot(world, v, e, ordered);
    let frame = world.resource::<SimTime>().frame;
    count(world, |c| {
        if ordered {
            c.ordered += 1;
        } else {
            c.cached += 1;
        }
        if ordered && cached {
            c.cached_but_serialized += 1;
        }
        c.this_frame.push((frame, v));
    });
}

/// A pinned pose: moved there; out of hiding into its group (vanilla's when the step came from
/// a snapshot, else the grid's); a snapshot step is a `SendNetworkUpdate`, an `EntityPosition`
/// one a `SendNetworkUpdate_Position`.
fn pose(world: &mut World, e: Entity, s: &Step, send: bool) {
    let hidden = world.get::<LimitNetworking>(e).is_some();
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = vec3(s.pos);
        tf.rotation = vec3(s.rot);
    }
    if let (Some(look), Some(swim)) = (s.look, s.swim) {
        crate::npc::networking::pin_target_state(world, e, look, swim);
    }
    if let Some(f) = s.flags {
        pin_brain_flags(world, e, f);
    }
    colliders::move_colliders(world, e);
    let group = s.group.unwrap_or_else(|| grid_group(world, e));
    if hidden {
        world.entity_mut(e).remove::<LimitNetworking>();
    }
    let was = world.get::<Networkable>(e).and_then(|n| n.group);
    // Gotcha: no grid regroup on `EntityPosition` steps (tried: 5x vanilla's bear/NPC destroys).
    if (hidden || s.group.is_some()) && switch_group(world, e, group) && was.is_some() {
        send_network_group_change(world, e);
    }
    crate::npc::follow(world, e);
    if !send {
        return;
    }
    if s.group.is_some() {
        world.entity_mut(e).insert(NetworkDirty);
    } else {
        send_network_update_position(world, e);
    }
}

/// A snapshot's brain-set flags ([`super::pins::brain_flags`]) on the puppet, unsent: the step's own
/// send carries them.
fn pin_brain_flags(world: &mut World, e: Entity, f: i32) {
    let Some(n) = world.get::<Networkable>(e) else { return };
    let mask = world.resource::<crate::truth::Prefabs>().get(n.prefab_id).map_or(0, super::pins::brain_flags);
    let cur = crate::base::flags::get(world, e);
    for bit in (0..32).map(|i| 1i32 << i).filter(|b| mask & b != 0 && (cur ^ f) & b != 0) {
        crate::base::flags::set_local(world, e, bit, f & bit != 0);
    }
}

/// Vanilla's group switch where it sent no snapshot: viewers of `group` get the `GroupChange`,
/// the others losing it its `EntityDestroy`.
fn regroup(world: &mut World, e: Entity, group: u32) {
    world.entity_mut(e).remove::<LimitNetworking>();
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
    }
    crate::npc::follow(world, e);
}

/// A pinned child's stand-in for HeldEntity.UpdateVisiblity_Holster/_Hand's `limitNetworking = false`;
/// with its parent hidden it shows with the parent instead (`npc::follow`).
fn show_child(world: &mut World, e: Entity) {
    let parent = world.get::<crate::children::SpawnedBy>(e).map(|p| p.0);
    let parent_hidden = parent.is_some_and(|p| world.get::<LimitNetworking>(p).is_some());
    if parent_hidden {
        world.entity_mut(e).insert(crate::npc::HiddenWithParent);
    } else {
        crate::entity::held::set_limit_networking(world, e, false);
    }
}

/// Out of every viewer's sight: the viewers losing it get its `EntityDestroy`.
fn hide(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(LimitNetworking);
    if switch_group(world, e, LIMBO_GROUP) {
        send_network_group_change(world, e);
    }
    crate::npc::follow(world, e);
}

