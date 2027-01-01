//! A recording's runtime world (`rsf.pins`, gather::pins) in place of the populations' rolls:
//! its population-spawned entities with their net ids, at startup or at their time; its
//! destroyed saved entities removed. Vanilla rolls them with `UnityEngine.Random`.

use bevy_ecs::prelude::*;

use super::Spawner;
use super::pin_spawn::{places, spawn};
use crate::entity::player::{Player, flags};
use crate::entity::invoke::Invoke;
use crate::entity::{NetId, NetIds, NetIndex, Transform, kill};
use crate::gather::pins::{SpawnPins, WorldPin};
use crate::sim::SimTime;

/// Pins with an `at`, latest first; their clock starts when the first player is in game.
#[derive(Resource, Debug, Default)]
pub struct Delayed {
    start: Option<f32>,
    /// `SpawnPins::hold_clock`: no start until `start_clock`.
    held: bool,
    pub(super) queue: Vec<WorldPin>,
    /// Pins with a `sink`, latest first.
    sinks: Vec<WorldPin>,
}

/// Startup: the saved entities the recording had destroyed are killed, the uids of the pins this
/// places reserved, and the ones without `at` spawned, each one's own ids taken after its uid as
/// vanilla's were (docs/net/replay/HOW-IT-WORKS.md § How it works (uid sequence)).
pub fn init(world: &mut World) {
    // Not the whole SpawnPins: its clock pins run to hundreds of MB.
    let pins = world.resource::<SpawnPins>();
    let (gone, pinned, uid_base, hold_clock) = (pins.gone.clone(), pins.world.clone(), pins.uid_base, pins.hold_clock);
    for uid in &gone {
        if let Some(e) = crate::entity::id_pins::pinned_entity(world, *uid) {
            kill::kill(world, e);
        }
    }
    let (mut later, now): (Vec<WorldPin>, Vec<WorldPin>) =
        pinned.iter().cloned().partition(|p| p.at.is_some());
    let mut ids = world.resource_mut::<NetIds>();
    if let Some(max) = now.iter().map(|p| p.uid).max() {
        ids.register(NetId(max));
    }
    ids.raise(uid_base.unwrap_or(0));
    if let Some(s) = world.remove_resource::<Spawner>() {
        let placed = |w: &World, p: &WorldPin| places(w, &s, p);
        crate::entity::id_pins::reserve(world, &pinned, placed, &s.skipped_prefabs);
        world.insert_resource(s);
        // Gotcha: reads the spawner (the jungle's loadouts)
        crate::entity::id_pins::reserve_spawns(world);
    }
    let mut sinks: Vec<WorldPin> = pinned.iter().filter(|p| p.sink.is_some()).cloned().collect();
    sinks.sort_by(|a, b| b.sink.unwrap_or(0.0).total_cmp(&a.sink.unwrap_or(0.0)));
    let placed = spawn(world, &now, false);
    let hosted = world.resource::<SpawnPins>().hosted.clone();
    let hosted = super::pin_live::place_all(world, &hosted);
    crate::gather::standing::place(world);
    crate::entity::player_pins::apply_view_angles(world);
    world.resource_mut::<NetIds>().seal();
    tracing::info!(
        "pins: {placed}/{} recorded entities placed (+{hosted} junk pile children), {} later, {} saved ones removed",
        now.len(),
        later.len(),
        gone.len()
    );
    later.sort_by(|a, b| b.at.unwrap_or(0.0).total_cmp(&a.at.unwrap_or(0.0)));
    world.insert_resource(Delayed { start: None, held: hold_clock, queue: later, sinks });
}

/// A replay starts the pins' clock now (pins with `hold_clock`); a no-op when unpinned.
pub fn start_clock(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let Some(mut d) = world.get_resource_mut::<Delayed>() else {
        return;
    };
    d.start = Some(now);
    d.held = false;
    crate::entity::group_pins::seed_order(world);
    crate::weapons::fishing::seed_order(world);
    crate::clocks::vanilla::start(world);
    crate::occlusion::seed::seed(world);
    arm_saved_despawns(world);
    crate::farming::pins::phase_restored(world);
    crate::deployable::farm::pins::phase_restored(world);
    crate::combat::pins::resume_saved_wounds(world);
    crate::animal::puppet::start_clock(world);
    crate::gather::standing::start_clock(world);
}

/// The saved entities whose despawn timer ran out in the recording (`stream_pins`
/// `saved_despawns`, on the pins' clock, which starts now) get it re-armed for then: a dropped
/// item's `IdleDestroy`, anything else's removal `Kill` (a corpse's `RemoveCorpse`, a bag's
/// `RemoveMe`).
fn arm_saved_despawns(world: &mut World) {
    let Some(pins) = world.get_resource::<SpawnPins>().map(|p| p.stream.saved_despawns.clone()) else {
        return;
    };
    for p in pins {
        let Some(e) = crate::entity::id_pins::pinned_entity(world, p.uid) else {
            tracing::debug!("pins: saved despawn of {} not found", p.uid);
            continue;
        };
        let item = world.get::<crate::entity::world_item::WorldItem>(e).is_some();
        let kind = if item {
            Invoke::IdleDestroy
        } else if crate::combat::drop_container::is_drop(world, e) {
            Invoke::DropRemoveMe
        } else if crate::combat::corpse_loot::is_corpse(world, e) || world.get::<crate::animal::corpse::AnimalCorpse>(e).is_some() {
            Invoke::RemoveCorpse
        } else {
            Invoke::Kill("")
        };
        crate::entity::invoke_lockstep::invoke(world, e, kind, p.at as f32);
    }
    crate::building::block::arm_window_closes(world);
}

/// The pins' clock origin: set once a player is in game.
fn start(world: &mut World, now: f32) -> Option<f32> {
    let d = world.resource::<Delayed>();
    if let Some(t) = d.start {
        return Some(t);
    }
    if d.held {
        return None;
    }
    let mut q = world.query::<&Player>();
    if !q.iter(world).any(|p| !p.has(flags::RECEIVING_SNAPSHOT)) {
        return None;
    }
    world.resource_mut::<Delayed>().start = Some(now);
    arm_saved_despawns(world);
    crate::farming::pins::phase_restored(world);
    crate::deployable::farm::pins::phase_restored(world);
    Some(now)
}

/// A replay's recorded world is pinned (its clock may not have started yet).
pub fn active(world: &World) -> bool {
    world.contains_resource::<Delayed>()
}

/// Seconds on the pins' clock (since the first player was in game); `None` before or unpinned.
pub fn clock(world: &World) -> Option<f64> {
    let start = world.get_resource::<Delayed>()?.start?;
    Some(f64::from(world.resource::<SimTime>().seconds() - start))
}

/// The recorded run of a repeating invoke (`ticks`, pins' clock) nearest its own `next` (sim
/// seconds) within `half` a period and still ahead, in sim seconds; `None` unpinned or none near.
pub fn nearest_tick(world: &World, ticks: &[f64], next: f32, half: f32) -> Option<f32> {
    nearest_run(world, ticks, next, half).map(|(_, at)| at)
}

/// [`nearest_tick`] with its index in `ticks`.
pub fn nearest_run(world: &World, ticks: &[f64], next: f32, half: f32) -> Option<(usize, f32)> {
    let clock = clock(world)?;
    let now = f64::from(world.resource::<SimTime>().seconds());
    let offset = now - clock;
    let target = f64::from(next) - offset;
    let i = ticks.partition_point(|&t| t < target);
    [i.checked_sub(1), Some(i)]
        .into_iter()
        .flatten()
        .filter_map(|j| Some((j, *ticks.get(j)?)))
        .filter(|&(_, t)| (t - target).abs() <= f64::from(half) && t + offset > now)
        .min_by(|a, b| (a.1 - target).abs().total_cmp(&(b.1 - target).abs()))
        .map(|(j, t)| (j, (t + offset) as f32 - SEND_LAG))
}

/// A recorded send trails its frame's start by about this much.
pub(crate) const SEND_LAG: f32 = 0.002;

/// The recorded variant among `options` for an effect sent now (`stream_pins` `lookups`).
pub fn lookup(world: &mut World, window: f64, options: &[String]) -> Option<String> {
    let t = clock(world)?;
    world.get_resource_mut::<SpawnPins>()?.stream.take_lookup(t, window, options)
}

/// The recorded lifetime of entity `e`, spawned now, in place of its `nominal` despawn delay
/// (`stream_pins` `despawns`).
pub fn despawn_after(world: &mut World, e: Entity, nominal: f32) -> f32 {
    let (Some(t), Some(n), Some(tf)) = (clock(world), world.get::<crate::entity::Networkable>(e), world.get::<Transform>(e)) else {
        return nominal;
    };
    let (prefab, p) = (n.prefab_id, tf.position);
    world
        .get_resource_mut::<SpawnPins>()
        .and_then(|mut s| s.stream.take_despawn(prefab, [p.x, p.y, p.z], t, nominal))
        .unwrap_or(nominal)
}

/// The recorded body (uid, spawn, `PhysImpact` signals on the pins' clock) of physics body `e`,
/// spawned now, and whether it matched as a spill's scattered item (`stream_pins` `impacts`);
/// `None` when unpinned or unmatched.
pub fn impacts(world: &mut World, e: Entity) -> Option<(crate::gather::stream_pins::ImpactPin, bool)> {
    let t = clock(world)?;
    let prefab = world.get::<crate::entity::Networkable>(e)?.prefab_id;
    let p = world.get::<Transform>(e)?.position;
    let itemid = world.get::<crate::entity::world_item::WorldItem>(e).map_or(0, |w| w.0.itemid);
    world.get_resource_mut::<SpawnPins>()?.stream.take_impacts(prefab, itemid, [p.x, p.y, p.z], t)
}

/// The recorded dropped-item merges due by the pins' clock (`stream_pins` `merges`).
pub fn merges_due(world: &mut World) -> Vec<crate::gather::stream_pins::MergePin> {
    let Some(t) = clock(world) else { return Vec::new() };
    world.get_resource_mut::<SpawnPins>().map_or_else(Vec::new, |mut s| s.stream.take_merges(t))
}

/// The delayed pins whose time has come, at their recorded time: a pin's contents take the uids
/// after it, as vanilla's (an unseen loot barrel's container and loot).
fn tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    if world.get_resource::<Delayed>().is_none_or(|d| d.queue.is_empty()) {
        return;
    }
    let Some(start) = start(world, now) else { return };
    let mut due = Vec::new();
    let mut d = world.resource_mut::<Delayed>();
    while d.queue.last().is_some_and(|p| p.at.unwrap_or(0.0) as f32 <= now - start) {
        due.extend(d.queue.pop());
    }
    let placed = spawn(world, &due, true);
    if placed > 0 {
        tracing::debug!("pins: {placed}/{} recorded entities placed at {:.1}s", due.len(), now - start);
    }
}

/// Each frame: the delayed pins and pinned junkpile sinks whose time has come, and sinking piles'
/// `KillMe`.
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    super::junkpile::tick(world, now);
    if world.get_resource::<Delayed>().is_none() {
        return;
    }
    tick(world);
    let Some(start) = start(world, now) else { return };
    if world.resource::<Delayed>().sinks.is_empty() {
        return;
    }
    let mut sinking = Vec::new();
    let mut d = world.resource_mut::<Delayed>();
    while d.sinks.last().is_some_and(|p| p.sink.unwrap_or(0.0) as f32 <= now - start) {
        sinking.extend(d.sinks.pop());
    }
    for p in sinking {
        let index = &world.resource::<NetIndex>().0;
        let Some(pile) = index.get(&NetId(p.uid)).copied() else {
            tracing::debug!("pins: sink of {} not placed", p.uid);
            continue;
        };
        let group: Vec<Entity> = p.sink_group.iter().filter_map(|u| index.get(&NetId(*u)).copied()).collect();
        super::junkpile::sink_and_destroy(world, pile, |w| {
            for e in group {
                if w.get_entity(e).is_ok() {
                    crate::entity::kill::kill(w, e);
                }
            }
        }, |_| {});
    }
}
