//! `PlanterBoxStatic`: every `respawnCheckTimer` seconds it refills its soil and plants a
//! fertilized, god-quality plant with favourable genes in each free female socket (sockets:
//! truth plants.json `staticPlanters`; spawnlist: entities.json). Deep-sea mode is not modelled.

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

/// `PlanterBoxStatic.ServerInit`: `InvokeRepeating(CreateStaticPlants, 1, respawnCheckTimer)`.
pub fn server_init(world: &mut World, e: Entity) {
    schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::CreateStaticPlants)), 1.0);
}

fn fields(world: &World, e: Entity) -> Option<(Vec<String>, bool, f32)> {
    let n = world.get::<crate::entity::Networkable>(e)?;
    world.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.fields.base.static_planter.clone()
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
    schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::CreateStaticPlants)), timer);
    // Random.Range(0, count)
    let pick = |fm: &mut rsf_farm::model::Farm| (!list.is_empty()).then(|| list[(fm.rng.next_u32() % list.len() as u32) as usize].clone());
    let Some(mut plant) = with_farm(world, |fm, _| {
        if let Some(p) = fm.planters.get_mut(&id) {
            p.soil_saturation = p.soil_saturation_max;
        }
        pick(fm)
    }) else { return };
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
        spawn_plant(world, e, id, path, local);
    }
}

/// `CreateEntity(plant, TransformPoint(socket), identity)`, `SetParent(planter)`, `Spawn`, then
/// Fertilize, SetGodQuality, SetMaxGrowingConditions, GenerateFavourableGenes.
fn spawn_plant(world: &mut World, planter: Entity, pid: u64, path: &str, local: Vec3) {
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(path) else { return };
    let pos = crate::parent::to_world(world, planter, local);
    let Some(g) = crate::entity::spawn::create_prefab(world, prefab, pos.into(), crate::math::Vec3::new(0.0, 0.0, 0.0), crate::math::Vec3::new(1.0, 1.0, 1.0)) else { return };
    world.entity_mut(g).insert((Child { parent: NetId(pid), bone: 0 }, crate::entity::bounds::WorldTransform));
    crate::building::unplanned::before_server_init(world, g);
    crate::lifecycle::server_init(world, g);
    crate::base::flags::set_local(world, g, GOD, true);
    let Some(id) = net_id(world, g) else { return };
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>();
    let chance = vars.and_then(|v| v.get("planterboxstatic.favourablegenechance")).and_then(|v| v.parse().ok()).unwrap_or(0.5);
    with_farm(world, |fm, env| {
        if !fm.growables.contains_key(&id) {
            return;
        }
        rsf_farm::growth::fertilize(fm, env, id);
        fm.gm(id).flags |= GOD;
        rsf_farm::quality::set_max_growing_conditions(fm, id);
        if let Some(w) = fm.props(id).genes {
            let mut genes = fm.g(id).genes;
            genes.generate_favourable(&w, chance, &mut fm.draws());
            fm.gm(id).genes = genes;
        }
        fm.effects.push(rsf_farm::model::Effect::Dirty(id));
    });
    crate::entity::network::send_network_update_immediate(world, g);
}
