//! The spawner as plugins see it (RsfHost/SpawnSync.cs): `SpawnHandler.AllSpawnPopulations`
//! with their distributions' counts out, plugins' field edits, `EnforceLimits` and
//! `FillPopulations` back. Only the populations the server runs are listed (`Spawner::skipped`
//! are not).

use bevy_ecs::prelude::*;
use rsf_plugins::spawns::SpawnPopulation;
use serde_json::Value;

use super::Spawner;
use super::env::Env;
use crate::entity::kill;
use crate::entity::spawn::Spawnable;
use crate::physics::Physics;
use crate::spawn::{PopulationDef, SpawnContext, SpawnConvars};

fn players(world: &World) -> u32 {
    world.get_resource::<crate::entity::groups::SubscriberIndex>().map_or(0, |s| s.0.len() as u32)
}

/// One object per population, in `AllSpawnPopulations` order.
pub fn populations_json(world: &World) -> String {
    let Some(s) = world.get_resource::<Spawner>() else { return String::new() };
    let (size, players, convars) = (s.layers().size, players(world), SpawnConvars::default());
    let all: Vec<SpawnPopulation> = s
        .handler
        .populations
        .iter()
        .map(|p| {
            let d = &p.def;
            SpawnPopulation {
                name: d.name.clone(),
                type_name: d.type_name.clone(),
                convar: d.population_convar.clone(),
                count: p.distribution.count,
                density: p.distribution.density,
                target: p.target_count(size, &convars, players),
                target_density: d.target_density,
                spawn_rate: d.spawn_rate,
                cluster_size_min: d.cluster_size_min,
                cluster_size_max: d.cluster_size_max,
                scale_with_large_maps: d.scale_with_large_maps,
                scale_with_spawn_filter: d.scale_with_spawn_filter,
                scale_with_server_population: d.scale_with_server_population,
                enforce_population_limits: d.enforce_population_limits,
                align_to_normal: d.align_to_normal,
            }
        })
        .collect();
    rsf_plugins::spawns::populations_json(&all)
}

/// `set <index> <json>` (changed fields), `enforce <0|1>` (EnforceLimits(forceAll)), `fill`.
pub fn apply(world: &mut World, cmd: &str) {
    let (verb, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
    match verb {
        "set" => {
            let Some((i, fields)) = rest.split_once(' ') else { return };
            let (Ok(i), Ok(v)) = (i.parse::<usize>(), serde_json::from_str::<Value>(fields)) else { return };
            if let Some(p) = world.get_resource_mut::<Spawner>().and_then(|s| s.into_inner().handler.populations.get_mut(i)) {
                set_fields(&mut p.def, &v);
            }
        }
        "enforce" => enforce_limits(world, rest.trim() == "1"),
        "fill" => super::fill::fill_all(world),
        _ => tracing::warn!("plugins: unknown spawn command {cmd:?}"),
    }
}

/// port: ConvarControlledSpawnPopulation.get_TargetDensity — read live from its convar, so a set
/// changes the populations it controls. true = `name` is such a convar.
#[crate::probe::hit]
pub fn set_population_convar(world: &mut World, name: &str, value: &str) -> bool {
    let Some(mut s) = world.get_resource_mut::<Spawner>() else { return false };
    let density = value.parse::<f32>().unwrap_or(0.0);
    let mut found = false;
    for p in &mut s.handler.populations {
        if p.def.population_convar.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(name)) {
            p.def.target_density = density;
            found = true;
        }
    }
    found
}

fn set_fields(d: &mut PopulationDef, v: &Value) {
    let f = |k: &str| v.get(k).and_then(Value::as_f64).map(|x| x as f32);
    let i = |k: &str| v.get(k).and_then(Value::as_i64).map(|x| x as i32);
    let b = |k: &str| v.get(k).and_then(Value::as_bool);
    d.target_density = f("targetDensity").unwrap_or(d.target_density);
    d.spawn_rate = f("spawnRate").unwrap_or(d.spawn_rate);
    d.cluster_size_min = i("clusterSizeMin").unwrap_or(d.cluster_size_min);
    d.cluster_size_max = i("clusterSizeMax").unwrap_or(d.cluster_size_max);
    d.scale_with_large_maps = b("scaleWithLargeMaps").unwrap_or(d.scale_with_large_maps);
    d.scale_with_spawn_filter = b("scaleWithSpawnFilter").unwrap_or(d.scale_with_spawn_filter);
    d.scale_with_server_population = b("scaleWithServerPopulation").unwrap_or(d.scale_with_server_population);
    d.enforce_population_limits = b("enforcePopulationLimits").unwrap_or(d.enforce_population_limits);
    d.align_to_normal = b("alignToNormal").unwrap_or(d.align_to_normal);
}

/// `(population filename id, how many over its target)` per limited population (`EnforceLimits`).
pub(super) fn excess(world: &mut World, force_all: bool, players: u32) -> Vec<(u32, i32)> {
    let Some(s) = world.remove_resource::<Spawner>() else { return Vec::new() };
    let phys = world.resource::<Physics>().clone();
    let w = Env { phys: &phys, layers: &s.layers, brains: None };
    let mut rng = s.rng.clone();
    let ctx = SpawnContext { world: &w, rng: &mut rng, handler: &s.handler.settings, convars: &SpawnConvars::default(), players };
    let out = s.handler.enforce_limits(&ctx, force_all).into_iter().map(|(p, n)| (s.handler.populations[p].def.filename_string_id, n)).collect();
    world.insert_resource(s);
    out
}

/// port: SpawnHandler.EnforceLimits(bool) at runtime — each excess population's first live
/// spawnables (vanilla: the first of an unordered FindObjectsByType) killed.
#[crate::probe::hit]
fn enforce_limits(world: &mut World, force_all: bool) {
    let players = players(world);
    for (id, n) in excess(world, force_all, players) {
        let victims: Vec<Entity> = world
            .query::<(Entity, &Spawnable)>()
            .iter(world)
            .filter(|(_, s)| s.population == id)
            .map(|(e, _)| e)
            .take(n as usize)
            .collect();
        for e in victims {
            kill::kill(world, e);
        }
    }
}
