//! `ChickenCoop`'s eggs: the 10 s hatch check, the chicken it spawns, and one that dies.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::coop::{AnimalName, Coop, MAX_CHICKENS};
use super::{Timer, animal, timer};
use crate::base::flags::{RESERVED1, RESERVED3};
use crate::deployable::ctx;
use crate::entity::bounds::StoredRotation;
use crate::entity::{NetId, NetIndex};
use crate::math::Vec3;
use crate::math::unity::builtins::euler3;
use crate::math::unity::transform::{Local, inverse_transform_point, transform_point};
use crate::truth::Prefabs;
use crate::vehicle::ballista::pose::entity_chain;

const HATCH_CHECK_RATE: f32 = 10.0;
/// `GetRandomMovePoint`'s tries at a spawn point clear by `CLEAR_RADIUS`.
const MOVE_POINT_TRIES: usize = 10;
const CLEAR_RADIUS: f32 = 0.25;
const SITE: &str = "ChickenCoop.SpawnChicken";

/// `if (!IsInvoking(CheckEggHatchState)) InvokeRepeating(CheckEggHatchState, 10, 10)`.
pub fn start_check(world: &mut World, coop: Entity) {
    if !ctx::is_invoking(world, coop, timer(Timer::EggHatchCheck)) {
        ctx::invoke_repeating(world, coop, timer(Timer::EggHatchCheck), HATCH_CHECK_RATE, HATCH_CHECK_RATE);
    }
}

/// port: ChickenCoop.CheckEggHatchState
#[crate::probe::hit]
pub fn check_egg_hatch_state(world: &mut World, coop: Entity) {
    ctx::rearm(world, coop, timer(Timer::EggHatchCheck), HATCH_CHECK_RATE);
    let now = ctx::now(world);
    let due: Vec<usize> = world.get::<Coop>(coop).map_or_else(Vec::new, |c| {
        c.animals.iter().enumerate().filter(|(_, a)| a.spawned_animal == 0 && a.time_until_hatch - now <= 0.0).map(|(i, _)| i).collect()
    });
    let mut hatched = false;
    for i in due {
        let Some(chicken) = spawn_chicken(world, coop) else { continue };
        let id = ctx::net_id(world, chicken);
        if let Some(a) = world.get_mut::<Coop>(coop).as_mut().and_then(|c| c.animals.get_mut(i)) {
            a.spawned_animal = id;
        }
        hatched = true;
        if let Some(path) = prefab_text(world, coop, "hatchEffect") {
            let at = world_position(world, chicken);
            crate::combat::effects::run_at(world, &path, at, PVec3::ZERO, 0);
        }
    }
    if hatched {
        ctx::set_local(world, coop, RESERVED1, false);
        ctx::cancel(world, coop, timer(Timer::EggHatchCheck));
        ctx::update(world, coop);
    }
}

/// port: ChickenCoop.SpawnChicken
#[crate::probe::hit]
fn spawn_chicken(world: &mut World, coop: Entity) -> Option<Entity> {
    let path = prefab_text(world, coop, "ChickenPrefab")?;
    let prefab = world.resource::<Prefabs>().id_of(&path)?;
    let local = random_move_point(world, coop)?;
    let at = transform_point(&entity_chain(world, coop), local);
    let turn = StoredRotation::new(euler3(0.0, crate::rand::unpinned_range(world, SITE, 0.0, 360.0), 0.0));
    let e = crate::entity::spawn::create_prefab_with(world, None, prefab, at.into(), turn.euler, Vec3::new(1.0, 1.0, 1.0), turn)?;
    crate::children::parenting::set_parent(world, e, Some(coop), 0, true, false);
    let n = crate::rand::unpinned_range_int(world, SITE, 0, 1000);
    let name = world.get_resource::<crate::truth::usernames::RandomUsernames>().map_or_else(String::new, |u| u.get(u64::from(n.cast_unsigned())).to_owned());
    animal::apply_starting_stats(world, e, SITE);
    world.entity_mut(e).insert(AnimalName(capitalised(&name)));
    crate::entity::spawn::finish_entity(world, e);
    Some(e)
}

/// `text[0].ToString().ToUpper() + text.Substring(1)`.
fn capitalised(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// port: ChickenCoop.GetRandomMovePoint — in the coop's space.
#[crate::probe::hit]
fn random_move_point(world: &mut World, coop: Entity) -> Option<PVec3> {
    if crate::conn::convars::flag(world, "server.farmchickenlocalavoidance", true) {
        for _ in 0..MOVE_POINT_TRIES {
            let p = random_spawn_point(world, coop)?;
            if is_location_clear(world, coop, p) {
                return Some(p);
            }
        }
    }
    random_spawn_point(world, coop)
}

/// `InverseTransformPoint(SpawnPoints[Random.Range(0, SpawnPoints.Length)].position)`.
fn random_spawn_point(world: &mut World, coop: Entity) -> Option<PVec3> {
    let id = ctx::prefab(world, coop)?.id;
    let points: Vec<Local> = world.resource::<Prefabs>().field_poses.all(id, "SpawnPoints").iter().flatten().map(|p| Local { position: p.position, rotation: p.rotation, scale: p.lossy_scale }).collect();
    let i = crate::rand::unpinned_range_int(world, SITE, 0, i32::try_from(points.len()).ok()?);
    let point = *points.get(usize::try_from(i).ok()?)?;
    let frame = entity_chain(world, coop);
    let mut chain = frame.clone();
    chain.push(point);
    Some(inverse_transform_point(&frame, transform_point(&chain, PVec3::ZERO)))
}

/// port: ChickenCoop.IsLocationClear
#[crate::probe::hit]
fn is_location_clear(world: &World, coop: Entity, at: PVec3) -> bool {
    let Some(c) = world.get::<Coop>(coop) else { return true };
    c.animals.iter().filter_map(|a| spawned(world, a.spawned_animal)).all(|e| {
        let Some(p) = entity_chain(world, e).last().map(|l| l.position) else { return true };
        let w = f64::from;
        let (x, y, z) = (w(p.x - at.x), w(p.y - at.y), w(p.z - at.z));
        (x * x + y * y + z * z) as f32 >= CLEAR_RADIUS * CLEAR_RADIUS
    })
}

/// port: ChickenCoop.OnAnimalDied — `parent` is the animal's `ParentCoop`.
#[crate::probe::hit]
pub fn on_animal_died(world: &mut World, animal: Entity) {
    let Some(coop) = crate::children::parent_of(world, animal).filter(|&c| ctx::is(world, c, "ChickenCoop")) else { return };
    let id = ctx::net_id(world, animal);
    let Some(mut c) = world.get_mut::<Coop>(coop) else { return };
    if let Some(i) = c.animals.iter().position(|a| a.spawned_animal == id) {
        c.animals.remove(i);
    }
    let full = c.animals.len() >= MAX_CHICKENS;
    ctx::set_local(world, coop, RESERVED3, full);
    ctx::update(world, coop);
}

/// `EntityRef.Get`: the chicken with net id `id` (0 = unset).
pub fn spawned(world: &World, id: u64) -> Option<Entity> {
    (id != 0).then(|| world.get_resource::<NetIndex>()?.0.get(&NetId(id)).copied())?
}

fn world_position(world: &World, e: Entity) -> PVec3 {
    transform_point(&entity_chain(world, e), PVec3::ZERO)
}

fn prefab_text(world: &World, e: Entity, field: &str) -> Option<String> {
    Some(ctx::prefab(world, e)?.io.as_ref()?.get(field)?.as_str()?.to_owned())
}
