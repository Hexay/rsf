//! Pinned animals (`rsf.pins` `animals`): each moves, plays and bites as the recording's did.
//! Vanilla's AI rolls with `UnityEngine.Random` and steers on a navmesh we do not have, so the
//! poses come from vanilla's stream; what they cause (group switches, the bite's damage) is ours.
//! Hidden = what no vanilla viewer could see: `limitNetworking` in Limbo, as vanilla parks such
//! entities, until its next pose.

use std::collections::VecDeque;
use std::time::Duration;

use bevy_ecs::prelude::*;

use super::chicken::{EggPin, spawn_egg};
use super::pins::{AnimalPin, BitePin, RpcPin, Step, hex};
use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::regroup::grid_group;
use crate::entity::rpc::rpc_to_group;
use crate::entity::saved::LimitNetworking;
use crate::entity::visibility::LIMBO_GROUP;
use crate::entity::{NetId, NetIndex, NetworkDirty, Networkable, Transform, colliders};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::sim::SimTime;

mod enter;
pub use enter::unhide_entering;

enum Event {
    Step(Step),
    Leave,
    Regroup(u32),
    Rpc(RpcPin),
    /// An NPC's later snapshot (`npc::apply_snapshot`); whether it sends itself (else its step does).
    Snap(String, bool),
    /// An NPC's grenade throw (`npc::throws`).
    Throw(Box<crate::npc::pins::ThrowPin>),
}

struct Puppet {
    uid: u64,
    /// Time order.
    events: VecDeque<(f64, Event)>,
}

#[derive(Resource, Default)]
pub struct Puppets {
    list: Vec<Puppet>,
    bites: VecDeque<BitePin>,
    eggs: VecDeque<EggPin>,
    /// The pins' clock origin: the first player's FinishLoading.
    start: Option<Duration>,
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

fn entity(world: &World, uid: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(uid)).copied()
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
    let mut list = Vec::new();
    let roots = npcs.iter().filter(|n| n.parent == 0).map(|n| AnimalPin {
        uid: n.uid,
        start: n.start,
        ..Default::default()
    });
    for p in pins.pins.iter().cloned().chain(roots) {
        if let Some(e) = entity(world, p.uid) {
            match &p.start {
                Some(s) => pose(world, e, s, false),
                None => hide(world, e),
            }
        }
    }
    for mut p in pins.pins {
        on_viewer_updates(world, &mut p.track);
        list.push(puppet(p, Vec::new()));
    }
    let n = npcs.len();
    for mut p in npcs {
        let moved = on_viewer_updates(world, &mut p.track);
        // A root's state snapshot is its delivery step's: it goes with the step, which sends it.
        let snap = |t: f64| moved.iter().find(|m| m.0 == t).map_or((t, true), |m| (m.1, false));
        let mut extra: Vec<(f64, Event)> = p
            .snaps
            .into_iter()
            .map(|s| {
                let (t, dirty) = snap(s.t);
                (t, Event::Snap(s.snapshot, dirty))
            })
            .collect();
        extra.extend(throws.iter().filter(|t| t.thrower == p.uid).map(|t| (t.t, Event::Throw(Box::new(t.clone())))));
        let a = AnimalPin { uid: p.uid, start: p.start, track: p.track, leaves: p.leaves, regroups: p.regroups, rpcs: p.rpcs };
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
    world.insert_resource(Puppets { list, bites: bites.into(), eggs: eggs.into(), start: None });
}

/// Moves each viewer's snapshot step onto that viewer's pinned update at or before it (vanilla's
/// send stamp trails the update that sent it): run there, it is that update's delivery, not the
/// next one's. Returns each moved step's `(pinned t, new t)`.
fn on_viewer_updates(world: &World, track: &mut [Step]) -> Vec<(f64, f64)> {
    let mut moved = Vec::new();
    for s in track.iter_mut().filter(|s| s.group.is_some() && s.viewer != 0) {
        let Some(at) = crate::entity::admission::pinned_update_near(world, s.viewer, s.t) else { continue };
        moved.push((s.t, s.t.min(at)));
        s.t = s.t.min(at);
    }
    moved
}

fn puppet(p: AnimalPin, mut events: Vec<(f64, Event)>) -> Puppet {
    events.extend(p.track.into_iter().map(|s| (s.t, Event::Step(s))));
    events.extend(p.leaves.into_iter().map(|t| (t, Event::Leave)));
    events.extend(p.regroups.into_iter().map(|r| (r.t, Event::Regroup(r.group))));
    events.extend(p.rpcs.into_iter().map(|r| (r.t, Event::Rpc(r))));
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    Puppet { uid: p.uid, events: events.into() }
}

/// When the next pinned event is due, as a loop deadline (`Sim::next_deadline`): vanilla's
/// server frames are finer than our Network rate. `EntityPosition` steps ride the next frame
/// instead (deadlines for them would multiply a replay's frames for traffic nothing compares).
pub fn next_due(world: &World) -> Option<Duration> {
    let p = world.get_resource::<Puppets>()?;
    let start = p.start?;
    // Gotcha: a regroup deadline splits frames (ballista-r10 probes 972→1106: same-frame RPCs reordered).
    let timed = |ev: &Event| !matches!(ev, Event::Regroup(_) | Event::Step(Step { group: None, .. }));
    let fronts = p.list.iter().filter_map(|a| a.events.iter().find(|(_, ev)| timed(ev)).map(|(t, _)| *t));
    let t = fronts.chain(p.bites.front().map(|b| b.t)).chain(p.eggs.front().map(|e| e.t)).min_by(f64::total_cmp)?;
    Some(at(start, t))
}

/// Each frame (Inbound): the pinned events now due, in time order per animal, then the bites.
pub fn frame(world: &mut World) {
    let Some(start) = world.get_resource::<Puppets>().and_then(|p| p.start) else {
        return;
    };
    let in_frame = crate::clocks::grid::due_in_frame(world);
    let due_at = |t: f64| in_frame(at(start, t));
    let mut due: Vec<(u64, Event)> = Vec::new();
    let mut bites = Vec::new();
    let mut eggs = Vec::new();
    {
        let mut p = world.resource_mut::<Puppets>();
        for a in &mut p.list {
            while a.events.front().is_some_and(|(t, _)| due_at(*t)) {
                due.extend(a.events.pop_front().map(|(_, ev)| (a.uid, ev)));
            }
        }
        while p.bites.front().is_some_and(|b| due_at(b.t)) {
            bites.extend(p.bites.pop_front());
        }
        while p.eggs.front().is_some_and(|e| due_at(e.t)) {
            eggs.extend(p.eggs.pop_front());
        }
    }
    for (uid, ev) in due {
        let Some(e) = entity(world, uid) else { continue };
        match ev {
            Event::Step(s) => step(world, e, &s),
            Event::Leave => hide(world, e),
            Event::Regroup(g) => regroup(world, e, g),
            Event::Rpc(r) => rpc_to_group(world, e, r.name, hex(&r.args)),
            Event::Snap(s, dirty) => crate::npc::apply_snapshot(world, e, &s, dirty),
            Event::Throw(t) => crate::npc::throws::throw(world, e, &t),
        }
    }
    for b in bites {
        match b.attacker {
            0 => super::bite::eat(world, &b),
            _ => super::bite::bite(world, &b),
        }
    }
    for egg in eggs {
        spawn_egg(world, &egg);
    }
    super::shadow::frame(world, tracked);
}

/// Pinned steps still to come for `uid` (its track is not spent).
fn tracked(world: &World, uid: u64) -> bool {
    world.get_resource::<Puppets>().is_some_and(|p| {
        p.list.iter().any(|a| a.uid == uid && a.events.iter().any(|(_, ev)| matches!(ev, Event::Step(_))))
    })
}

/// A pinned step. A snapshot vanilla sent one viewer is that viewer's delivery of an update:
/// queued for it alone (each viewer's delivery is its own step), after an invalidation unless
/// vanilla sent it cached (BasePlayer.SendEntitySnapshots: cached sends unordered). An unknown
/// viewer (or one not connected) falls back to `pose`'s SendNetworkUpdate to all.
fn step(world: &mut World, e: Entity, s: &Step) {
    let viewer = (s.group.is_some() && s.viewer != 0).then(|| crate::entity::admission::viewer_of(world, s.viewer)).flatten();
    let Some(v) = viewer else {
        return pose(world, e, s, true);
    };
    pose(world, e, s, false);
    crate::entity::admission::queue_update_for(world, e, v, !s.cached);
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

/// Vanilla's group switch where it sent no snapshot: viewers of `group` get the `GroupChange`,
/// the others losing it its `EntityDestroy`.
fn regroup(world: &mut World, e: Entity, group: u32) {
    world.entity_mut(e).remove::<LimitNetworking>();
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
    }
    crate::npc::follow(world, e);
}

/// Out of every viewer's sight: the viewers losing it get its `EntityDestroy`.
fn hide(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(LimitNetworking);
    if switch_group(world, e, LIMBO_GROUP) {
        send_network_group_change(world, e);
    }
    crate::npc::follow(world, e);
}

