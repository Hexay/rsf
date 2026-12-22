//! `SpawnHandler.SpawnGroupTick` under lockstep: a 1 s wait, then `SpawnRepeating` on each entry
//! of `SpawnHandler.SpawnGroups` — the scene groups and the individual spawners, in tools/tap
//! SpawnOrder's `{type}{place}` order — one per frame. The first entry runs mid-frame (after the
//! wait, before the invokes), each later one at the end of a frame (`waitForEndOfFrame`). A scene
//! group's clock starts as SpawnOrder sets it: `delta + (2·Phase(key#0) − 1)·variance`.

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::{SpawnGroups, create, data, spawn};
use crate::math::Vec3;
use crate::rand;
use crate::spawn::quat::Quat;
use crate::truth::StringPool;

const SPAWN_INITIAL: &str = "SpawnGroup.SpawnInitial";

/// An `IndividualSpawner` SpawnHandler holds (truth `individuals`, `$handlerIndex` ≥ 0).
#[derive(Debug, Clone)]
pub struct Individual {
    /// `$type`: `IndividualSpawner` or a subclass; SpawnOrder sorts by it first.
    pub type_name: String,
    pub place: String,
    pub prefab: u32,
    pub position: Vec3,
    pub rotation: Quat,
    pub one_time: bool,
    pub respawn: (f32, f32),
    pub spawned: Option<Entity>,
    pub next_spawn_time: f32,
    /// `customBoundsCheckMask` when `useCustomBoundsCheckMask`, else SpawnHandler's mask applies.
    pub bounds_mask: Option<i32>,
    /// See `data::Group::handler_index`.
    pub handler_index: Option<i64>,
}

pub fn parse_individuals(json: &Value, pool: &StringPool) -> Vec<Individual> {
    let list = json.get("individuals").and_then(Value::as_array).into_iter().flatten().filter(|v| data::handler_index(v).is_some());
    list.filter_map(|v| {
        Some(Individual {
            handler_index: data::handler_index(v),
            type_name: v.get("$type")?.as_str()?.to_owned(),
            place: data::place(v),
            prefab: pool.get(v.get("entityPrefab")?.as_str()?),
            position: data::vec(v, "$position"),
            rotation: data::quat(v, "$rotation"),
            one_time: data::b(v, "oneTimeSpawner"),
            respawn: (data::f(v, "respawnDelayMin"), data::f(v, "respawnDelayMax")),
            spawned: None,
            next_spawn_time: -1.0,
            bounds_mask: data::b(v, "useCustomBoundsCheckMask").then(|| data::i(v, "customBoundsCheckMask")),
        })
    })
    .collect()
}

/// A `LocalClock.TimedEvent` of a timed group.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub time: f32,
    pub delta: f32,
    pub variance: f32,
}

#[derive(Debug, Clone, Copy)]
enum Entry {
    Group(usize),
    Individual(usize),
}

#[derive(Debug, Clone, Copy)]
enum At {
    /// `waitForSeconds(1)` until this time.
    Wait(f32),
    /// The next entry, run at the end of this frame.
    Walk(usize),
    /// The walk is done: the loop's leading `waitForEndOfFrame`.
    Top,
}

#[derive(Resource, Debug)]
pub struct GroupTick {
    walk: Vec<Entry>,
    at: At,
}

/// The walk's order at the start frame (clocks are the groups' Awake draws): the coroutine's wait ends
/// 1 s in (vanilla det census: the first entry at frame 32). Order: a loaded save registers its
/// groups in SpawnOrder's `{type}{place}` order; a fresh world in its map spawn order, the truth
/// boot's `$handlerIndex` for that world (vanilla fresh boot: harbor_2 Crates_spawner first).
pub fn install(world: &mut World) {
    let fresh = crate::determinism::start::boots_fresh(world);
    let Some(s) = world.get_resource::<SpawnGroups>() else { return };
    let rank = |h: Option<i64>| if fresh { h.unwrap_or(i64::MAX) } else { 0 };
    let mut keyed: Vec<((i64, String), Entry)> = Vec::new();
    for (i, l) in s.live.iter().enumerate().filter(|(_, l)| l.def.registered) {
        let key = format!("{}{}", l.def.type_name, l.def.place);
        keyed.push(((rank(l.def.handler_index), key), Entry::Group(i)));
    }
    keyed.extend(s.individuals.iter().enumerate().map(|(i, d)| ((rank(d.handler_index), format!("{}{}", d.type_name, d.place)), Entry::Individual(i))));
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    tracing::info!("spawn group tick: {} entries", keyed.len());
    world.insert_resource(GroupTick { walk: keyed.into_iter().map(|k| k.1).collect(), at: At::Wait(1.0) });
}

/// A group awoken after the start frame joins the list's end (ListHashSet.Add).
pub(super) fn register(world: &mut World, i: usize) {
    let place = world.resource::<SpawnGroups>().live[i].def.place.clone();
    if let Some(mut t) = world.get_resource_mut::<GroupTick>() {
        t.walk.push(Entry::Group(i));
        tracing::debug!("spawn group tick: {place} registered, {} entries", t.walk.len());
    }
}

#[crate::probe::hit]
/// port: SpawnGroup.OnDestroy — `SpawnGroups.Remove` (ListHashSet: the last entry takes its slot).
pub(super) fn unregister(world: &mut World, i: usize) {
    if let Some(l) = world.resource_mut::<SpawnGroups>().live.get_mut(i) {
        l.def.registered = false;
    }
    let Some(mut t) = world.get_resource_mut::<GroupTick>() else { return };
    if let Some(at) = t.walk.iter().position(|e| matches!(e, Entry::Group(g) if *g == i)) {
        t.walk.swap_remove(at);
    }
}

/// The coroutine's mid-frame resume (WaitForSeconds): before the frame's invokes.
pub fn mid_frame(world: &mut World) {
    let Some(&GroupTick { at: At::Wait(until), .. }) = world.get_resource::<GroupTick>() else { return };
    let time = crate::determinism::start::time(world);
    if time < until {
        return;
    }
    world.resource_mut::<GroupTick>().at = At::Walk(1);
    let first = world.resource::<GroupTick>().walk.first().copied();
    if let Some(e) = first {
        spawn_repeating(world, e, time);
    }
}

/// The coroutine's end-of-frame resume (waitForEndOfFrame).
pub fn end_of_frame(world: &mut World) {
    let Some(t) = world.get_resource::<GroupTick>() else { return };
    let (at, entry) = (t.at, match t.at {
        At::Walk(i) => t.walk.get(i).copied(),
        _ => None,
    });
    let time = crate::determinism::start::time(world);
    let next = match (at, entry) {
        (At::Walk(i), Some(e)) => {
            if let Entry::Group(g) = e {
                let d = &world.resource::<SpawnGroups>().live[g].def;
                tracing::trace!("spawn group tick: walk {i} {}{} at t {time}", d.type_name, d.place);
            }
            spawn_repeating(world, e, time);
            At::Walk(i + 1)
        }
        (At::Walk(i), None) => {
            tracing::debug!("spawn group tick: walk of {i} done at t {time}");
            At::Top
        }
        (At::Top, _) => At::Wait(time + 1.0),
        (At::Wait(w), _) => At::Wait(w),
    };
    world.resource_mut::<GroupTick>().at = next;
}

fn spawn_repeating(world: &mut World, e: Entry, time: f32) {
    match e {
        Entry::Group(i) => group_spawn_repeating(world, i, time),
        Entry::Individual(i) => individual_spawn_repeating(world, i, time),
    }
}

#[crate::probe::hit]
/// port: SpawnGroup.SpawnRepeating — a due event takes the current spawn delta and variance; then
/// LocalClock.Tick: it spawns and redraws its time.
fn group_spawn_repeating(world: &mut World, i: usize, time: f32) {
    let Some(mut c) = world.resource::<SpawnGroups>().live[i].clock else { return };
    if time <= c.time {
        return;
    }
    (c.delta, c.variance) = super::group_port::spawn_delta_variance(world, &world.resource::<SpawnGroups>().live[i].def);
    spawn::spawn_tick(world, i);
    let next = time + c.delta + rand::unpinned_range(world, "LocalClock.Tick", -c.variance, c.variance);
    world.resource_mut::<SpawnGroups>().live[i].clock = Some(Clock { time: next, ..c });
}

#[crate::probe::hit]
/// port: IndividualSpawner.SpawnRepeating — TODO: ObjectRetired's respawn delay draw when the
/// entity dies.
fn individual_spawn_repeating(world: &mut World, i: usize, time: f32) {
    let d = &world.resource::<SpawnGroups>().individuals[i];
    if d.one_time || time < d.next_spawn_time {
        return;
    }
    try_spawn_entity(world, i);
}

#[crate::probe::hit]
/// port: IndividualSpawner.TrySpawnEntity — a blocked spawner draws its next spawn time;
/// `enableSaving` off unless `oneTimeSpawner`.
fn try_spawn_entity(world: &mut World, i: usize) {
    let d = world.resource::<SpawnGroups>().individuals[i].clone();
    // port: IndividualSpawnerNexusOnly.TrySpawnEntity — active only under NexusServer.Started, never true here
    if d.type_name == "IndividualSpawnerNexusOnly" {
        return;
    }
    if d.spawned.is_some_and(|e| world.get_entity(e).is_ok()) {
        return;
    }
    if !super::individual_port::has_space_to_spawn(world, Some(d.prefab), d.position.into(), d.rotation.into(), d.bounds_mask) {
        let time = crate::determinism::start::time(world);
        let next = time + rand::unpinned_range(world, "IndividualSpawner.TrySpawnEntity", d.respawn.0, d.respawn.1);
        world.resource_mut::<SpawnGroups>().individuals[i].next_spawn_time = next;
        return;
    }
    let e = create::create(world, d.prefab, d.position, d.rotation, !d.one_time);
    world.resource_mut::<SpawnGroups>().individuals[i].spawned = e;
}

#[crate::probe::hit]
/// port: SpawnHandler.InitialSpawn — its groups' half (`spawn.respawn_groups` on): each entry of
/// `SpawnGroups`, in [`GroupTick`]'s order. The populations' half is `populate::fill::initial`.
/// A fresh world's only (`ServerMgr.Initialize` skips it when the save loaded).
pub fn initial_spawn(world: &mut World) {
    // `j < SpawnGroups.Count` per step: a dwelling spawned here registers its groups at the end
    let mut j = 0;
    world.insert_resource(crate::deep_sea_nav::DefaultNavBuilding);
    while let Some(e) = world.get_resource::<GroupTick>().and_then(|t| t.walk.get(j).copied()) {
        j += 1;
        match e {
            // IndividualSpawner.SpawnInitial is TrySpawnEntity
            Entry::Individual(i) => {
                let d = &world.resource::<SpawnGroups>().individuals[i];
                tracing::debug!("spawn groups: initial {j} {}{}", d.type_name, d.place);
                try_spawn_entity(world, i)
            }
            Entry::Group(i) => {
                let d = &world.resource::<SpawnGroups>().live[i].def;
                tracing::debug!("spawn groups: initial {j} {}{} active {} initial {}", d.type_name, d.place, d.active, d.wants_initial);
                // a recording with SpawnInitial calls (fresh boots) pins each group's draws by its call
                crate::rand::end_call(world, SPAWN_INITIAL);
                crate::rand::with_nested(world, SPAWN_INITIAL, |world| spawn::spawn_initial(world, i))
            }
        }
    }
    crate::rand::end_call(world, SPAWN_INITIAL);
    world.remove_resource::<crate::deep_sea_nav::DefaultNavBuilding>();
    tracing::info!("spawn groups: initial spawn walked {j} entries");
}

crate::probe::inventory::submit! {
    crate::watch::Static {
        path: "SpawnHandler.Instance.SpawnGroups.Count",
        read: |w| crate::probe::V::Int(spawn_handler_count(w) as i64),
        set: None,
    }
}

/// `SpawnHandler.SpawnGroups.Count`: registered groups plus IndividualSpawners. GroupTick
/// (lockstep only) holds the list; elsewhere it is counted from `SpawnGroups`.
pub fn spawn_handler_count(world: &World) -> usize {
    if let Some(t) = world.get_resource::<GroupTick>() {
        return t.walk.len();
    }
    world.get_resource::<SpawnGroups>().map_or(0, |s| s.live.iter().filter(|l| l.def.registered).count() + s.individuals.len())
}
