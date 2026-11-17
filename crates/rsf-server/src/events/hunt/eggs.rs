//! The hunt's collectables (`CollectableEasterEgg`): the initial spawn round around the active
//! players, pickups and the replacements they spawn.

use bevy_ecs::prelude::*;
use rsf_physics::math::unity::normalized_managed;
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use super::Hunt;
use crate::base::flags::{DISABLED, RESERVED1, RESERVED2, RESERVED3};
use crate::deployable::ctx::{self, Rpc};
use crate::entity::Transform;
use crate::entity::rpc_server::RpcError;
use crate::math::Vec3;

/// `EggHuntEvent.CAST_LAYERS`.
const CAST_LAYERS: i32 = 10_551_297;
/// `maxEggPerPlayer`.
const MAX_PER_PLAYER: usize = 25;
const UP: PVec3 = v3(0.0, 1.0, 0.0);

/// `ownerUserID`.
#[derive(Component, Debug, Clone, Copy)]
pub struct EggOwner(pub u64);

/// `lastPickupStartTime` (realtimeSinceStartup).
#[derive(Component, Debug, Clone, Copy)]
struct PickupStart(f32);

/// `SpawnInitialEggs`' casts resume on the frame after `ServerInit` (`WaitUntil` a finished job).
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct ResumeFrame(u64);

pub fn is_egg(world: &World, e: Entity) -> bool {
    crate::events::is(world, e, "CollectableEasterEgg")
}

/// port: CollectableEasterEgg.ServerInit — one of Reserved1–3 at random.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let n = crate::rand::range_int(world, "CollectableEasterEgg.ServerInit", 0, 3);
    for (i, f) in [RESERVED1, RESERVED2, RESERVED3].into_iter().enumerate() {
        ctx::set_local(world, e, f, n == i as i32);
    }
    ctx::update(world, e);
}

fn pos_of(world: &World, e: Entity) -> PVec3 {
    world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into())
}

fn height(world: &World, p: PVec3) -> f32 {
    world.resource::<crate::world::WorldInfo>().height.height(p.x, p.z)
}

/// port: EggHuntEvent.SpawnEggs → SpawnInitialEggs' first pass: 4–5 casts per visible active
/// player (`eggVision` 0), 100 m above a point 15–25 m off; the casts resolve next frame.
#[crate::probe::hit]
pub fn spawn_eggs(world: &mut World, e: Entity) {
    let mut pending = Vec::new();
    for p in crate::admin::active_players(world) {
        let Some(userid) = world.get::<crate::entity::player::Player>(p).map(|p| p.userid) else { continue };
        // StartCoroutine runs SpawnInitialEggs to its first yield inside SpawnEggs
        let n = crate::rand::range_int(world, "EggHuntEvent.SpawnEggs", 4, 6);
        let at = pos_of(world, p);
        for _ in 0..n {
            let from = random_spawn_point(world, at, PVec3::ZERO, 15.0, 25.0, false) + UP * 100.0;
            pending.push((from, userid));
        }
    }
    let frame = world.resource::<crate::sim::SimTime>().frame + 1;
    if let Some(mut h) = world.get_mut::<Hunt>(e) {
        h.pending = pending;
    }
    world.entity_mut(e).insert(ResumeFrame(frame));
}

/// port: EggHuntEvent.SpawnInitialEggs' resumes — each cast's hit (else the terrain height
/// under it), then the eggs disabled and owned, in cast order.
#[crate::probe::hit]
pub(super) fn resume(world: &mut World, e: Entity) {
    let frame = world.resource::<crate::sim::SimTime>().frame;
    if world.get::<ResumeFrame>(e).is_none_or(|r| r.0 > frame) {
        return;
    }
    world.entity_mut(e).remove::<ResumeFrame>();
    let pending = world.get_mut::<Hunt>(e).map(|mut h| std::mem::take(&mut h.pending)).unwrap_or_default();
    let filter = QueryFilter::mask(CAST_LAYERS);
    for (from, owner) in pending {
        let hit = world.get_resource::<crate::physics::Physics>().and_then(|ph| ph.world.raycast(from, -UP, 105.0, &filter));
        let at = hit.map_or_else(|| v3(from.x, height(world, from), from.z), |h| h.point);
        if let Some(egg) = spawn_egg_at_point(world, e, at, owner, true)
            && let Some(l) = player_eggs(world, e, owner)
        {
            l.push(egg);
        }
    }
}

/// port: EggHuntEvent.StartEvent → EnableEggs — every egg's Disabled cleared.
#[crate::probe::hit]
pub(super) fn start_event(world: &mut World, e: Entity) {
    let eggs: Vec<Entity> = world.get::<Hunt>(e).map_or(Vec::new(), |h| h.spawned.iter().flat_map(|(_, l)| l.clone()).collect());
    for egg in eggs {
        if world.get_entity(egg).is_ok() {
            ctx::set(world, egg, DISABLED, false);
        }
    }
}

/// port: EggHuntEvent.GetRandomSpawnPoint — `onUnitSphere` (no aim) or a 90° cone round `aim`,
/// flattened, `Range(min, max)` out; the height from a 105 m cast or the terrain.
#[crate::probe::hit]
fn random_spawn_point(world: &mut World, pos: PVec3, aim: PVec3, min: f32, max: f32, raycast: bool) -> PVec3 {
    let dir = if aim == PVec3::ZERO {
        let [x, y, z] = crate::rand::on_unit_sphere(world, "EggHuntEvent.GetRandomSpawnPoint");
        v3(x, y, z)
    } else {
        crate::weapons::launcher::aim_cone_direction(world, 90.0, aim)
    };
    let to = pos + dir * 10.0;
    let flat = normalized_managed(v3(to.x - pos.x, 0.0, to.z - pos.z));
    let mut v = pos + flat * crate::rand::range(world, "EggHuntEvent.GetRandomSpawnPoint", min, max);
    let hit = raycast
        .then(|| world.get_resource::<crate::physics::Physics>()?.world.raycast(v + UP * 100.0, -UP, 105.0, &QueryFilter::mask(CAST_LAYERS)))
        .flatten();
    v.y = hit.map_or_else(|| height(world, v), |h| h.point.y);
    v
}

/// port: EggHuntEvent.SpawnEggAtPoint (+ the caller's owner, Disabled while warming up, Spawn)
/// — lifted to the water over ocean/lake/river topology, a random huntable.
#[crate::probe::hit]
fn spawn_egg_at_point(world: &mut World, hunt: Entity, mut pos: PVec3, owner: u64, disabled: bool) -> Option<Entity> {
    let layers = world.get_resource::<crate::world::layers::TerrainLayers>();
    if let Some(l) = layers.filter(|l| l.topology.topology(l.normalize(pos.x), l.normalize(pos.z)) & 0x14080 != 0) {
        let water = l.water_level(pos.x, pos.z);
        if water > height(world, pos) && pos.y < water {
            pos.y = water;
        }
    }
    let paths = world.get::<Hunt>(hunt)?.huntables.clone();
    let i = crate::rand::range_int(world, "EggHuntEvent.SpawnEggAtPoint", 0, paths.len() as i32) as usize;
    crate::events::spawn_with(world, paths.get(i)?, Vec3::new(pos.x, pos.y, pos.z), |world, egg| {
        world.entity_mut(egg).insert(EggOwner(owner));
        if disabled {
            ctx::set_local(world, egg, DISABLED, true);
        }
    })
}

/// port: EggHuntEvent.TryGetPlayerEggs
#[crate::probe::hit]
fn player_eggs(world: &mut World, hunt: Entity, userid: u64) -> Option<&mut Vec<Entity>> {
    let h = world.get_mut::<Hunt>(hunt)?.into_inner();
    let i = match h.spawned.iter().position(|(u, _)| *u == userid) {
        Some(i) => i,
        None => {
            h.spawned.push((userid, Vec::new()));
            h.spawned.len() - 1
        }
    };
    Some(&mut h.spawned[i].1)
}

/// port: CollectableEasterEgg.RPC_StartPickUp (guard IsVisible(3))
#[crate::probe::hit]
pub fn rpc_start_pick_up(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let now = crate::sim::real_time(world, ctx::now(world));
    world.entity_mut(rpc.target).insert(PickupStart(now));
    Ok(())
}

/// port: CollectableEasterEgg.RPC_PickUp (guard IsVisible(3)) — 0.8–2 s after the start unless
/// an `EasterBasket` is held; during an active hunt it scores and gives `itemToGive`; the effect
/// and the kill run with no hunt too.
#[crate::probe::hit]
pub fn rpc_pick_up(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (e, player) = (rpc.target, rpc.player);
    let now = crate::sim::real_time(world, ctx::now(world));
    let held = world.get::<PickupStart>(e).map_or(0.0, |s| s.0);
    let dt = now - held;
    let basket = crate::entity::holster::active_held(world, player).is_some_and(|h| crate::events::is(world, h, "EasterBasket"));
    if !basket && (dt > 2.0 || dt < 0.8) {
        return Ok(());
    }
    if let Some(hunt) = super::server_event(world) {
        if !world.get::<Hunt>(hunt).is_some_and(super::is_event_active) {
            return Ok(());
        }
        on_egg_collected(world, hunt, player, e);
        let give = crate::events::raw_field(world, e, "itemToGive").and_then(|v| v.as_str().and_then(|s| s.strip_prefix("item:")).map(str::to_owned));
        let id = give.and_then(|s| world.resource::<crate::truth::ItemDefinitions>().by_name(&s).map(|d| d.itemid));
        if let Some(id) = id {
            crate::guns::ammo::give_to_player(world, player, id, 1);
        }
    }
    if let Some(fx) = crate::events::raw_field(world, e, "pickupEffect").and_then(|v| v.as_str().map(str::to_owned)) {
        crate::combat::effects::run_at(world, &fx, pos_of(world, e) + UP * 0.3, UP, 0);
    }
    crate::entity::kill::kill(world, e);
    Ok(())
}

/// port: EggHuntEvent.OnEggCollected — the score, the egg off its owner's list, then 1–2 more
/// (`eggVision` 0) 15–25 m ahead of the collector, the oldest past 25 killed.
#[crate::probe::hit]
fn on_egg_collected(world: &mut World, hunt: Entity, player: Entity, egg: Entity) {
    super::awards::increment_score(world, hunt, player);
    let owner = world.get::<EggOwner>(egg).map_or(0, |o| o.0);
    if let Some(l) = world.get_mut::<Hunt>(hunt).map(|h| h.into_inner()).and_then(|h| h.spawned.iter_mut().find(|(u, _)| *u == owner)) {
        l.1.retain(|&g| g != egg);
    }
    let extra = crate::rand::range_int(world, "EggHuntEvent.OnEggCollected", 0, 2);
    let n = crate::rand::range_int(world, "EggHuntEvent.OnEggCollected", 1 + extra, 2 + extra);
    let userid = ctx::userid(world, player);
    for _ in 0..n {
        let full = player_eggs(world, hunt, userid).filter(|l| l.len() + 1 > MAX_PER_PLAYER).map(|l| l.remove(0));
        if let Some(first) = full.filter(|&g| world.get_entity(g).is_ok()) {
            crate::entity::kill::kill(world, first);
        }
        let forward = crate::combat::player::body_forward(world, player);
        let at = random_spawn_point(world, pos_of(world, player), forward, 15.0, 25.0, true);
        if let Some(g) = spawn_egg_at_point(world, hunt, at, userid, false)
            && let Some(l) = player_eggs(world, hunt, userid)
        {
            l.push(g);
        }
    }
}
