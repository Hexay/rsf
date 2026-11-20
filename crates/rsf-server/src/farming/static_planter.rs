//! `PlanterBoxStatic`: every `respawnCheckTimer` seconds it refills its soil and plants a
//! fertilized, god-quality plant with favourable genes in each free female socket (sockets:
//! truth plants.json `staticPlanters`; spawnlist: entities.json). In the deep sea (the floating
//! cities' planters) it checks every 120 s, plants ripe, and waits `DeepSeaRespawnCheckTimer`
//! since its last plant unless the opening reset that (`OnDeepSeaSpawned`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::{Farming, net_id, with_farm};
use crate::base::slots::Child;
use crate::deployable::{Timer as DeployTimer, farm::Timer};
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::{NetId, Transform};

/// `Flags.Reserved1`, GrowableEntity's GodSpawn.
const GOD: i32 = 0x80;

/// Static planter prefab id → its female sockets' local positions.
#[derive(Resource, Debug, Clone, Default)]
pub struct StaticSockets(pub HashMap<u32, Vec<Vec3>>);

pub fn load(world: &mut World, plants: &serde_json::Value) {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let f = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0) as f32;
    let mut s = StaticSockets::default();
    for (path, r) in plants["staticPlanters"].as_object().into_iter().flatten() {
        let Some(id) = prefabs.id_of(path) else { continue };
        s.0.insert(id, r["sockets"].as_array().into_iter().flatten().map(|p| v3(f(&p[0]), f(&p[1]), f(&p[2]))).collect());
    }
    world.insert_resource(s);
}

/// `PlantProperties.State.Ripe`
const RIPE: i32 = 6;
/// `InvokeRepeating`'s rate in deep-sea mode.
const DEEP_SEA_RATE: f32 = 120.0;

/// `lastDeepSeaSpawn` (a `TimeSince`): the `Time.time` it counts from. Absent = 0.
#[derive(Component, Clone, Copy, Debug)]
pub struct LastDeepSeaSpawn(pub f32);

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "lastDeepSeaSpawn",
        read: |w, e| fields(w, e).map(|_| crate::probe::V::F32(w.get::<LastDeepSeaSpawn>(e).map_or(0.0, |l| l.0))),
        set: Some(|w, e, v| {
            let t = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("not an f32: {v}"))?;
            w.entity_mut(e).insert(LastDeepSeaSpawn(t));
            Ok(())
        }),
    }
}

// a prefab constant (truth): pre may only restate it
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "randomPerSlot",
        read: |w, e| fields(w, e).map(|f| crate::probe::V::Bool(f.1)),
        set: Some(|w, e, v| match (fields(w, e), v.as_bool()) {
            (Some(f), Some(b)) if f.1 == b => Ok(()),
            _ => Err(format!("randomPerSlot {v}: the prefab's is {:?}", fields(w, e).map(|f| f.1))),
        }),
    }
}

/// `PlanterBoxStatic.ServerInit`: `InvokeRepeating(CreateStaticPlants, 1, DeepSeaMode ? 120 : respawnCheckTimer)`.
pub fn server_init(world: &mut World, e: Entity) {
    schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::CreateStaticPlants)), 1.0);
}

fn fields(world: &World, e: Entity) -> Option<(Vec<String>, bool, f32)> {
    let n = world.get::<crate::entity::Networkable>(e)?;
    world.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.fields.base.static_planter.clone()
}

/// port: PlanterBoxStatic.get_DeepSeaMode
#[crate::probe::hit]
fn deep_sea_mode(world: &World, e: Entity) -> bool {
    crate::deep_sea::is_entity_inside_deep_sea(world, e)
}

fn convar(world: &World, name: &str, default: f32) -> f32 {
    world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get(name)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// Deep-sea mode's wait: too soon since the last plant (`DeepSeaRespawnCheckTimer`), or the
/// manager busy.
fn deep_sea_waits(world: &mut World, e: Entity) -> bool {
    let since = crate::determinism::start::time(world) - world.get::<LastDeepSeaSpawn>(e).map_or(0.0, |l| l.0);
    let busy = crate::deep_sea::instance(world).is_some_and(|m| crate::base::flags::has(world, m, crate::base::flags::BUSY));
    since < convar(world, "planterboxstatic.deepsearespawnchecktimer", 600.0) || busy
}

/// port: PlanterBoxStatic.OnDeepSeaSpawned — each deep-sea planter (`AllStaticPlanters`, in
/// ServerInit order: ascending net id) plants now.
#[crate::probe::hit]
pub fn on_deep_sea_spawned(world: &mut World) {
    let mut all: Vec<(u64, Entity)> = world.query::<(Entity, &crate::entity::Networkable)>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    all.retain(|&(_, e)| fields(world, e).is_some());
    all.sort_unstable_by_key(|p| p.0);
    for (_, e) in all {
        if deep_sea_mode(world, e) {
            // `lastDeepSeaSpawn = float.MaxValue`: counts from −MaxValue
            world.entity_mut(e).insert(LastDeepSeaSpawn(-f32::MAX));
            create_static_plants(world, e);
        }
    }
}

/// `IsSpawnPointFreeSearch`: no growable child within 0.05 of the socket (parent-local).
fn is_free(world: &World, planter: Entity, children: &[u64], local: Vec3) -> bool {
    !children.iter().filter_map(|c| super::entity_of(world, *c)).any(|c| {
        let Some(t) = world.get::<Transform>(c) else { return false };
        (crate::parent::to_local(world, planter, t.position.into()) - local).length() < 0.05
    })
}

/// port: PlanterBoxStatic.CreateStaticPlants
#[crate::probe::hit]
pub fn create_static_plants(world: &mut World, e: Entity) {
    let (Some(id), Some((list, per_slot, timer))) = (net_id(world, e), fields(world, e)) else { return };
    let deep = deep_sea_mode(world, e);
    schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::CreateStaticPlants)), if deep { DEEP_SEA_RATE } else { timer });
    // Random.Range(0, count)
    let pick = |fm: &mut rsf_farm::model::Farm| (!list.is_empty()).then(|| list[(fm.rng.next_u32() % list.len() as u32) as usize].clone());
    let Some(mut plant) = with_farm(world, |fm, _| {
        if let Some(p) = fm.planters.get_mut(&id) {
            p.soil_saturation = p.soil_saturation_max;
        }
        pick(fm)
    }) else { return };
    if deep && deep_sea_waits(world, e) {
        return;
    }
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    let sockets = prefab.and_then(|p| world.get_resource::<StaticSockets>()?.0.get(&p).cloned()).unwrap_or_default();
    for local in sockets {
        let children = world.resource::<Farming>().0.planters.get(&id).map(|p| p.children.clone()).unwrap_or_default();
        if !is_free(world, e, &children, local) {
            continue;
        }
        if per_slot {
            plant = with_farm(world, |fm, _| pick(fm)).flatten();
        }
        let Some(path) = plant.as_deref() else { continue };
        if spawn_plant(world, e, id, path, local, deep) {
            let now = crate::determinism::start::time(world);
            world.entity_mut(e).insert(LastDeepSeaSpawn(now));
        }
    }
}

/// `CreateEntity(plant, TransformPoint(socket), identity)`, `SetParent(planter)`, `Spawn`, then
/// Fertilize, SetGodQuality, SetMaxGrowingConditions, GenerateFavourableGenes, ripe in the deep
/// sea; whether it is a growable.
fn spawn_plant(world: &mut World, planter: Entity, pid: u64, path: &str, local: Vec3, deep: bool) -> bool {
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(path) else { return false };
    let pos = crate::parent::to_world(world, planter, local);
    let Some(g) = crate::entity::spawn::create_prefab(world, prefab, pos.into(), crate::math::Vec3::new(0.0, 0.0, 0.0), crate::math::Vec3::new(1.0, 1.0, 1.0)) else { return false };
    world.entity_mut(g).insert((Child { parent: NetId(pid), bone: 0 }, crate::entity::bounds::WorldTransform));
    crate::building::unplanned::before_server_init(world, g);
    crate::lifecycle::server_init(world, g);
    crate::base::flags::set_local(world, g, GOD, true);
    let Some(id) = net_id(world, g) else { return false };
    let chance = convar(world, "planterboxstatic.favourablegenechance", 0.5);
    let growable = with_farm(world, |fm, env| {
        if !fm.growables.contains_key(&id) {
            return false;
        }
        rsf_farm::growth::fertilize(fm, env, id);
        fm.gm(id).flags |= GOD;
        rsf_farm::quality::set_max_growing_conditions(fm, id);
        if let Some(w) = fm.props(id).genes {
            let mut genes = fm.g(id).genes;
            genes.generate_favourable(&w, chance, &mut fm.draws());
            fm.gm(id).genes = genes;
        }
        if deep {
            rsf_farm::growth::change_state(fm, env, id, RIPE, false, false);
        }
        fm.effects.push(rsf_farm::model::Effect::Dirty(id));
        true
    });
    crate::entity::network::send_network_update_immediate(world, g);
    growable == Some(true)
}
