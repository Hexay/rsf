//! The egg hunts (docs/server/EVENTS.md § Halloween hunt): `EggHuntEvent` and its
//! `HalloweenHunt` (the `event_halloween` schedule's target), collectables around the active
//! players (`eggs`), scores and awards (`awards`). Prefab data = truth entities.json's raw fields.

mod awards;
mod eggs;

use bevy_ecs::prelude::*;

use crate::base::flags::{RESERVED1, RESERVED2};
use crate::deployable::ctx;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep;

pub use awards::save;
pub use eggs::{rpc_pick_up, rpc_start_pick_up};

/// `EggHuntEvent.durationSeconds` (static, no convar).
const DURATION: f32 = 180.0;
/// `Invoke(Cooldown, 10f)`.
const COOLDOWN: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    StartEvent,
    Cooldown,
    DoNetworkUpdate,
}

/// `EggHunter`.
#[derive(Debug, Clone)]
pub struct Hunter {
    pub userid: u64,
    pub name: String,
    pub eggs: i32,
}

/// An `EggHuntEvent`'s state. The dictionaries keep insertion order (no removals: .NET's).
#[derive(Component, Debug, Clone, Default)]
pub struct Hunt {
    pub warmup: f32,
    pub warn: f32,
    pub time_alive: f32,
    /// `HuntableResourcePathCached`.
    pub huntables: Vec<String>,
    /// `placementAwards`: (shortname, amount).
    pub awards: Vec<(String, f32)>,
    /// `_eggHunters`.
    pub hunters: Vec<Hunter>,
    /// `_spawnedEggs`.
    pub spawned: Vec<(u64, Vec<Entity>)>,
    /// `SpawnInitialEggs`' casts waiting for the coroutine's next frame: (from, owner).
    pub pending: Vec<(rsf_physics::Vec3, u64)>,
    /// The spawn frame: its first `Update` is the next frame's.
    pub born: u64,
}

/// `EggHuntEvent.serverEvent`.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ServerEvent(pub Option<Entity>);

fn is_hunt(world: &World, e: Entity) -> bool {
    super::is(world, e, "EggHuntEvent")
}

/// `serverEvent`, null once destroyed (`DestroyShared`).
pub fn server_event(world: &World) -> Option<Entity> {
    world.get_resource::<ServerEvent>().and_then(|s| s.0).filter(|&e| world.get::<Hunt>(e).is_some())
}

/// port: EggHuntEvent.ServerInit — the previous server event killed, eggs spawned,
/// `Invoke(StartEvent, warmupTime)`. BaseHuntEvent.ServerInit caches the huntables' paths.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if is_hunt(world, e) {
        init_hunt(world, e);
    } else if eggs::is_egg(world, e) {
        eggs::server_init(world, e);
    }
}

fn init_hunt(world: &mut World, e: Entity) {
    let f = |n: &str| super::raw_field(world, e, n);
    let num = |v: Option<serde_json::Value>| v.and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let huntables = f("HuntablePrefab").and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let awards = f("placementAwards").and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let hunt = Hunt {
        warmup: num(f("warmupTime")),
        warn: num(f("warnTime")),
        huntables: huntables.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect(),
        awards: awards
            .iter()
            .filter_map(|a| Some((a["itemDef"].as_str()?.strip_prefix("item:")?.to_owned(), a["amount"].as_f64()? as f32)))
            .collect(),
        born: world.resource::<crate::sim::SimTime>().frame,
        ..Default::default()
    };
    let warmup = hunt.warmup;
    world.entity_mut(e).insert(hunt);
    if let Some(old) = server_event(world).filter(|&o| o != e) {
        crate::entity::kill::kill(world, old);
    }
    world.insert_resource(ServerEvent(Some(e)));
    eggs::spawn_eggs(world, e);
    invoke_lockstep::invoke(world, e, Invoke::Event(super::Timer::Hunt(Timer::StartEvent)), warmup);
}

/// port: EggHuntEvent.IsEventActive
#[crate::probe::hit]
pub fn is_event_active(h: &Hunt) -> bool {
    h.time_alive > h.warmup && h.time_alive - h.warmup < DURATION
}

/// port: EggHuntEvent.Update — the warning (Reserved1), then at the end (Reserved2) the eggs
/// killed, the winners announced and awarded, `Invoke(Cooldown, 10)`. The initial eggs'
/// coroutine resumes here (`eggs::resume`).
#[crate::probe::hit]
pub fn update(world: &mut World) {
    let (dt, frame) = world.get_resource::<crate::sim::SimTime>().map_or((0.0, 0), |t| (t.delta, t.frame));
    let mut hunts: Vec<Entity> = crate::entity::net_cached::with_query::<Entity, With<Hunt>, _>(world, |q, w| q.iter(w).collect());
    hunts.sort_by_key(|&e| ctx::net_id(world, e));
    for e in hunts {
        eggs::resume(world, e);
        let Some(mut h) = world.get_mut::<Hunt>(e).filter(|h| h.born != frame) else { continue };
        h.time_alive += dt;
        let (t, warn) = (h.time_alive - h.warmup, h.warn);
        let cooling = invoke_lockstep::pending(world, e, Invoke::Event(super::Timer::Hunt(Timer::Cooldown)));
        let mut changed = false;
        if t > DURATION - warn {
            changed |= ctx::set_local(world, e, RESERVED1, true);
        }
        if t > DURATION && !cooling {
            changed |= ctx::set_local(world, e, RESERVED2, true);
            awards::cleanup_eggs(world, e);
            awards::print_winners_and_award(world, e);
            invoke_lockstep::invoke(world, e, Invoke::Event(super::Timer::Hunt(Timer::Cooldown)), COOLDOWN);
        }
        if changed {
            ctx::update(world, e);
        }
    }
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::StartEvent => eggs::start_event(world, e),
        Timer::Cooldown => cooldown(world, e),
        Timer::DoNetworkUpdate => ctx::update(world, e),
    }
}

/// port: EggHuntEvent.Cooldown
#[crate::probe::hit]
fn cooldown(world: &mut World, e: Entity) {
    invoke_lockstep::cancel(world, e, Invoke::Event(super::Timer::Hunt(Timer::Cooldown)));
    crate::entity::kill::kill(world, e);
}

/// `rsf.call` on a hunt: `IncrementScore <player>`.
pub fn scenario_call(world: &mut World, e: Entity, method: &str, player: Option<Entity>) -> bool {
    match (method, player) {
        ("IncrementScore", Some(p)) if world.get::<Hunt>(e).is_some() => {
            awards::increment_score(world, e, p);
            true
        }
        _ => false,
    }
}

/// port: EggHuntEvent.QueueUpdate — `Invoke(DoNetworkUpdate, 2)` unless pending.
#[crate::probe::hit]
fn queue_update(world: &mut World, e: Entity) {
    let kind = Invoke::Event(super::Timer::Hunt(Timer::DoNetworkUpdate));
    if !invoke_lockstep::pending(world, e, kind) {
        invoke_lockstep::invoke(world, e, kind, 2.0);
    }
}
