//! Junk piles' spawn groups: each pile's prefab groups awake (at load, or at a population's
//! spawn), and its `SpawnInitialCoroutine` — `WaitForSeconds(1)`, then per `spawngroups` entry a
//! `waitForEndOfFrame` and its SpawnInitial, so one group per frame end. The pile's end:
//! `super::junk_sink`.

use bevy_ecs::prelude::*;

use super::{SpawnGroups, junk_sink, npc, spawn};
use crate::conn::convars;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::{Networkable, Transform};
use crate::sim::SimTime;
use crate::spawn::quat::Quat;
use crate::truth::Prefabs;

/// `JunkPile.DestroyIfSpawnOnSleepingBagTime`.
const SLEEPING_BAG_CHECK: f32 = 4.0;

/// A pile's coroutine: its groups (live indices, `spawngroups` order), the next one, and the
/// frame that spawned the last.
#[derive(Debug, Clone)]
struct Coroutine {
    until: f32,
    groups: Vec<usize>,
    next: usize,
    last: Option<u64>,
}

#[derive(Resource, Debug, Default)]
pub struct Coroutines(Vec<Coroutine>);

/// A pile [`spawned`] already started (a fresh boot's initial fill), skipped by [`install`].
#[derive(Component)]
struct Started;

#[crate::probe::hit]
/// port: JunkPile.ServerInit of the restored piles, in load order — the groups' Awake
/// (load-time draws: call before lockstep's stream), StartTimeout and
/// `StartCoroutine(SpawnInitialCoroutine)`, then Spawn's sleeping-bag check. Their draws come before
/// the start frame's InitState: initial state, pinned from the scenario's vanilla rand records.
pub fn install(world: &mut World) {
    // saved::load spawns in file order, so the entity index is the load order
    let all: Vec<_> = world.query_filtered::<(Entity, &Networkable), Without<Started>>().iter(world).map(|(e, n)| (e.index(), e, n.prefab_id)).collect();
    let prefabs = world.resource::<Prefabs>();
    let mut piles: Vec<_> = all.into_iter().filter(|p| prefabs.get(p.2).is_some_and(|i| i.is("JunkPile"))).collect();
    piles.sort_unstable();
    let mut out = Vec::new();
    let mut spawned = Vec::new();
    for (_, e, prefab) in piles {
        let Some(order) = world.get_resource::<SpawnGroups>().and_then(|s| s.dwellings.get(&prefab)).map(|d| d.spawn_groups.clone()) else { continue };
        let Some(tf) = world.get::<Transform>(e).copied() else { continue };
        let live = awake_attached(world, prefab, e, tf);
        let groups = order.iter().filter_map(|&g| live.get(g).copied()).collect();
        out.push(Coroutine { until: 1.0, groups, next: 0, last: None });
        spawned.push(e);
    }
    world.get_resource_or_init::<Coroutines>().0.extend(out);
    // SaveRestore: every record's Awake at CreateEntity, then each one's Spawn → ServerInit; without
    // a handler to come their draws would only shift sim streams
    let handler = crate::entity::invoke_lockstep::on_handler(world);
    for e in spawned.into_iter().filter(|_| handler) {
        start_timeout(world, e, crate::rand::range);
        sleeping_bag_check(world, e, crate::rand::range);
    }
}

/// `Random.Range(float, float)` in a site: pinned at load ([`install`]), unpinned for a pile a
/// population spawns ([`spawned`]).
type Draw = fn(&mut World, &str, f32, f32) -> f32;

/// port: JunkPile.StartTimeout — GhostShip's override is empty.
#[crate::probe::hit]
fn start_timeout(world: &mut World, e: Entity, draw: Draw) {
    let ghost = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("GhostShip"));
    if ghost {
        return;
    }
    let timeout = 1800.0 + draw(world, "JunkPile.StartTimeout", -30.0, 30.0);
    invoke_randomized(world, e, junk_sink::TIME_OUT, timeout, -1.0, 0.0);
    invoke_randomized(world, e, junk_sink::CHECK_EMPTY, 10.0, 30.0, 5.0);
}

/// JunkPile.Spawn's `Invoke(KillIfOnSleepingBag, DestroyIfSpawnOnSleepingBagTime, half)`, if
/// `DestroyIfSpawnOnSleepingBag`.
fn sleeping_bag_check(world: &mut World, e: Entity, draw: Draw) {
    if !convars::flag(world, "junkpile.destroyifspawnonsleepingbag", true) {
        return;
    }
    let time = convars::float(world, "junkpile.destroyifspawnonsleepingbagtime", SLEEPING_BAG_CHECK);
    let half = time * 0.5;
    let check = time + draw(world, "FacepunchBehaviour.Invoke", -half, half);
    invoke_randomized(world, e, junk_sink::ON_BAG, check, -1.0, 0.0);
}

/// The pile's groups awake (`npc::dwelling_awake`), each `attachToParent` group's on `e`.
fn awake_attached(world: &mut World, prefab: u32, e: Entity, tf: Transform) -> Vec<usize> {
    let live = npc::dwelling_awake(world, prefab, tf.position, Quat::euler(tf.rotation));
    for &g in &live {
        let l = &mut world.resource_mut::<SpawnGroups>().live[g];
        l.owner = Some(e);
        if l.def.attach_to_parent {
            l.attach = Some(e);
        }
    }
    live
}

/// A pile awake but not yet spawned.
pub struct Pile {
    water: bool,
    /// Its live groups, in prefab group order.
    live: Vec<usize>,
    /// Those of `spawngroups`, in its order.
    initial: Vec<usize>,
}

/// A spawned pile's groups' Awake (at instantiate, before `Spawn`); None for other prefabs.
pub fn awake(world: &mut World, e: Entity) -> Option<Pile> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let info = world.resource::<Prefabs>().get(prefab).filter(|i| i.is("JunkPile"))?;
    let water = info.is("JunkPileWater");
    let order = world.get_resource::<SpawnGroups>()?.dwellings.get(&prefab).map(|d| d.spawn_groups.clone()).unwrap_or_default();
    let tf = world.get::<Transform>(e).copied()?;
    world.entity_mut(e).insert(Started);
    let live = awake_attached(world, prefab, e, tf);
    let initial = order.iter().filter_map(|&g| live.get(g).copied()).collect();
    Some(Pile { water, live, initial })
}

/// [`awake`] of a pile no population placed (`entity.spawn`, a plugin's); a recorded one's spawns are pins themselves, a
/// ghost ship's come with its deep sea ([`spawn_whole`]).
pub fn awake_unplaced(world: &mut World, e: Entity) -> Option<Pile> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    if !world.resource::<Prefabs>().get(prefab).is_some_and(|i| i.is("JunkPile") && !i.is("GhostShip")) {
        return None;
    }
    let stands = world.get::<Transform>(e)?.position;
    let at = spawn_position(world, prefab, stands);
    if at != stands {
        world.get_mut::<Transform>(e)?.position = at;
        crate::entity::colliders::move_colliders(world, e);
    }
    if crate::populate::pinned::active(world) { None } else { awake(world, e) }
}

#[crate::probe::hit]
/// port: JunkPile.ServerInit of a spawned pile, after base.ServerInit — StartTimeout (GhostShip's is
/// empty), `StartCoroutine(SpawnInitialCoroutine)`; then JunkPileWater.ServerInit's
/// EnqueueNearPlayersCheck.
pub fn server_init(world: &mut World, e: Entity, pile: &Pile) {
    start_timeout(world, e, crate::rand::unpinned_range);
    let until = crate::determinism::start::time(world) + 1.0;
    let groups = pile.initial.clone();
    world.get_resource_or_init::<Coroutines>().0.push(Coroutine { until, groups, next: 0, last: None });
    if pile.water {
        invoke_randomized(world, e, "JunkPileWater.EnqueueNearPlayersCheck", 0.0, 0.75, 0.25);
    }
}

#[crate::probe::hit]
/// port: JunkPile.Spawn — after `base.Spawn` (its network update and its nested children), the sleeping-bag check, then
/// its subclass's. The pile may be gone after this.
pub fn spawned(world: &mut World, e: Entity) {
    sleeping_bag_check(world, e, crate::rand::unpinned_range);
    super::junk_misplaced::kill_misplaced(world, e);
}

/// [`awake`], [`server_init`] and [`spawned`] in one: the pile's live groups.
/// TODO(exact): a ghost ship's `base.Spawn` lies between the last two.
pub fn spawn_whole(world: &mut World, e: Entity) -> Vec<usize> {
    let Some(pile) = awake(world, e) else { return Vec::new() };
    server_init(world, e, &pile);
    spawned(world, e);
    pile.live
}

/// port: JunkPileWater.Spawn — before `base.Spawn`, the pile moves to the water surface
/// (`GetWaterSurface(waves: false, volumes: false)`). Other prefabs keep `pos`.
#[crate::probe::hit]
pub fn spawn_position(world: &World, prefab: u32, mut pos: crate::math::Vec3) -> crate::math::Vec3 {
    if world.resource::<Prefabs>().get(prefab).is_some_and(|i| i.is("JunkPileWater")) {
        pos.y = crate::events::cargo::water_surface(world, rsf_physics::v3(pos.x, pos.y, pos.z));
    }
    pos
}

/// End of frame: each resumed pile's next group.
pub fn end_of_frame(world: &mut World) {
    let Some(mut c) = world.remove_resource::<Coroutines>() else { return };
    let (time, frame) = (crate::determinism::start::time(world), world.resource::<SimTime>().frame);
    // a killed pile's coroutine ends with it (`junk_sink::on_destroy`)
    if let Some(s) = world.get_resource::<SpawnGroups>() {
        c.0.retain(|co| co.groups.iter().all(|&g| s.live[g].owner.is_some()));
    }
    for co in &mut c.0 {
        if time >= co.until && co.last != Some(frame) && co.next < co.groups.len() {
            spawn::spawn_initial(world, co.groups[co.next]);
            co.next += 1;
            co.last = Some(frame);
        }
    }
    c.0.retain(|co| co.next < co.groups.len());
    world.insert_resource(c);
}
