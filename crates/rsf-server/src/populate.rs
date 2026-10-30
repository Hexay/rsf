//! The live `SpawnHandler` (`spawn` is the pure port): built at startup over the map's layers,
//! counting the save's spawnables, `EnforceLimits`, the initial fill (skipped when a save
//! loaded — ServerMgr.cs:620-645), then `SpawnTick` every `spawn.tick_populations` s. Only
//! populations whose every prefab is a type the server simulates are run (`skipped`). A recorded
//! world (`rsf.pins`) replaces the fill and the ticks (`pinned`).

mod env;
pub mod junkpile;
pub mod pinned;

use bevy_ecs::prelude::*;
use env::Env;

use crate::entity::bounds::EntityScale;
use crate::entity::spawn::{Despawned, Spawnable, spawn_prefab_as};
use crate::entity::{NetId, Networkable, Transform, colliders, kill};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::sim::SimTime;
use crate::spawn::decor::{DecorComponent, scale_only};
use crate::spawn::quat::Quat;
use crate::spawn::{SpawnContext, SpawnConvars, SpawnHandler, XorshiftRng};
use crate::truth::Prefabs;
use crate::truth::spawns::SpawnPopulations;
use crate::world::WorldInfo;
use crate::world::layers::TerrainLayers;

/// Entity types a population may spawn: what M2 simulates.
const SIMULATED: &[&str] = &[
    "CollectibleEntity",
    "ResourceEntity",
    "BushEntity",
    "LootContainer",
    "JunkPile",
];

/// Whether the prefab is an entity type in [`SIMULATED`].
fn simulated(world: &World, prefab: u32) -> bool {
    world
        .resource::<Prefabs>()
        .get(prefab)
        .is_some_and(|info| SIMULATED.iter().any(|t| info.is(t)))
}

#[derive(Resource)]
pub struct Spawner {
    pub handler: SpawnHandler,
    layers: TerrainLayers,
    rng: XorshiftRng,
    next_tick: f32,
    /// Populations not run, with the type that stops them.
    pub skipped: Vec<(String, String)>,
}

impl Spawner {
    /// The map's topology/biome/splat (`TerrainMeta`'s maps).
    pub fn layers(&self) -> &TerrainLayers {
        &self.layers
    }
}

/// Builds the spawner and registers the save's spawnables; with no save, the initial fill.
pub fn init(world: &mut World, defs: SpawnPopulations, layers: TerrainLayers, loaded_save: bool) {
    let prefabs = world.resource::<Prefabs>().clone();
    let known: Vec<(u32, String)> = prefabs.iter().map(|p| (p.id, p.path.clone())).collect();
    let all: Vec<_> = defs
        .populations
        .into_iter()
        .chain(defs.convar_populations)
        .collect();
    let mut handler = SpawnHandler::new(defs.handler, all, &known, &layers);
    let mut skipped = Vec::new();
    handler.populations.retain(|p| {
        let bad = p.prefabs.iter().find_map(|e| {
            let info = prefabs.get(e.id)?;
            (!SIMULATED.iter().any(|t| info.is(t))).then(|| info.type_name.clone())
        });
        if let Some(t) = &bad {
            skipped.push((p.def.name.clone(), t.clone()));
        }
        bad.is_none() && !p.prefabs.is_empty()
    });
    for (i, p) in handler.populations.iter_mut().enumerate() {
        p.index = i;
    }
    tracing::info!(
        "spawn: {} populations run, {} skipped (types not simulated)",
        handler.populations.len(),
        skipped.len()
    );
    for (name, t) in &skipped {
        tracing::debug!("spawn: skipped {name} ({t})");
    }
    let seed = world.resource::<WorldInfo>().seed;
    let mut spawner = Spawner {
        handler,
        layers,
        rng: XorshiftRng(seed.max(1)),
        next_tick: crate::spawn::SpawnConvars::default().tick_populations,
        skipped,
    };
    apply_restored_scale(world, &spawner);
    let saved: Vec<(Entity, Spawnable)> = world
        .query::<(Entity, &Spawnable)>()
        .iter(world)
        .map(|(e, s)| (e, *s))
        .collect();
    for (_, s) in &saved {
        if let Some(i) = spawner.handler.by_filename_id(s.population) {
            spawner.handler.add_instance(i, s.prefab, s.position);
        }
    }
    world.insert_resource(spawner);
    enforce_limits(world, &saved);
    if world.get_resource::<SpawnPins>().is_some_and(SpawnPins::pins_world) {
        pinned::init(world);
    } else if !loaded_save {
        run(world, true);
    }
}

/// port: ResourceEntity/BushEntity.InitShared for restored ones — the decor scale.
fn apply_restored_scale(world: &mut World, s: &Spawner) {
    let seed = world.resource::<WorldInfo>().seed;
    let phys = world.resource::<Physics>().clone();
    let w = Env {
        phys: &phys,
        layers: &s.layers,
    };
    let mut q = world.query::<(Entity, &Networkable, &Transform)>();
    let list: Vec<_> = q
        .iter(world)
        .map(|(e, n, t)| (e, n.id.0, n.prefab_id, *t))
        .collect();
    for (e, id, prefab, tf) in list {
        if let Some(scale) = decor_scale(world, prefab, tf.position, tf.rotation, seed, &w) {
            tracing::debug!("decor scale of {id} (prefab {prefab}) at {:?}: {scale:?}", tf.position);
            world.entity_mut(e).insert(EntityScale(scale.into()));
            colliders::move_colliders(world, e);
        }
    }
}

fn decor_scale(
    world: &World,
    prefab: u32,
    pos: Vec3,
    rot: Vec3,
    seed: u32,
    w: &Env,
) -> Option<Vec3> {
    let info = world.resource::<Prefabs>().get(prefab)?;
    if !(info.is("ResourceEntity") || info.is("BushEntity")) || info.components.decor.is_empty() {
        return None;
    }
    let decor: Vec<DecorComponent> = info
        .components
        .decor
        .iter()
        .filter_map(DecorComponent::from_json)
        .collect();
    Some(scale_only(&decor, pos, Quat::euler(rot), seed, w))
}

/// port: SpawnHandler.EnforceLimits — the excess of each limited population killed, first ones first.
fn enforce_limits(world: &mut World, saved: &[(Entity, Spawnable)]) {
    let Some(s) = world.remove_resource::<Spawner>() else {
        return;
    };
    let phys = world.resource::<Physics>().clone();
    let w = Env {
        phys: &phys,
        layers: &s.layers,
    };
    let mut rng = s.rng.clone();
    let ctx = SpawnContext {
        world: &w,
        rng: &mut rng,
        handler: &s.handler.settings,
        convars: &SpawnConvars::default(),
        players: 0,
    };
    let excess = s.handler.enforce_limits(&ctx, false);
    world.insert_resource(s);
    for (pop, n) in excess {
        let id = world.resource::<Spawner>().handler.populations[pop]
            .def
            .filename_string_id;
        let victims: Vec<Entity> = saved
            .iter()
            .filter(|(_, s)| s.population == id)
            .map(|(e, _)| *e)
            .take(n as usize)
            .collect();
        for e in victims {
            kill::kill(world, e);
        }
    }
}

/// The spawn tick (Housekeeping, 1 Hz): despawned spawnables leave their populations; every
/// `spawn.tick_populations` seconds each population refills (`SpawnRepeating`).
pub fn spawn_tick(world: &mut World) {
    let despawned = world
        .get_resource_mut::<Despawned>()
        .map(|mut d| std::mem::take(&mut d.0));
    if let (Some(list), Some(mut s)) = (despawned, world.get_resource_mut::<Spawner>()) {
        for d in list {
            if let Some(i) = s.handler.by_filename_id(d.population) {
                s.handler.remove_instance(i, d.prefab, d.position);
            }
        }
    }
    let now = world.resource::<SimTime>().seconds();
    if world.contains_resource::<pinned::Delayed>() {
        return pinned::tick(world);
    }
    let due = world
        .get_resource::<Spawner>()
        .is_some_and(|s| now >= s.next_tick);
    if due {
        if let Some(mut s) = world.get_resource_mut::<Spawner>() {
            s.next_tick = now + SpawnConvars::default().tick_populations;
        }
        run(world, false);
    }
}

/// One fill of every population: `SpawnInitial` or `SpawnRepeating`, each decision spawned now.
fn run(world: &mut World, initial: bool) {
    let Some(mut s) = world.remove_resource::<Spawner>() else {
        return;
    };
    let phys = world.resource::<Physics>().clone();
    let players = world
        .resource::<crate::entity::groups::SubscriberIndex>()
        .0
        .len() as u32;
    let layers = s.layers.clone();
    let w = Env {
        phys: &phys,
        layers: &layers,
    };
    let mut rng = s.rng.clone();
    let settings = s.handler.settings.clone();
    let convars = SpawnConvars::default();
    let mut ctx = SpawnContext {
        world: &w,
        rng: &mut rng,
        handler: &settings,
        convars: &convars,
        players,
    };
    let ids: Vec<u32> = s
        .handler
        .populations
        .iter()
        .map(|p| p.def.filename_string_id)
        .collect();
    let mut try_spawn = |d: &crate::spawn::SpawnDecision| -> bool {
        let tf = Transform { position: d.position, rotation: d.rotation.to_euler() };
        place(world, None, d.prefab_id, tf, ids[d.population], &w, !initial)
    };
    let placed = if initial {
        s.handler.fill_populations(&mut ctx, &mut try_spawn)
    } else {
        s.handler.spawn_tick(&mut ctx, &mut try_spawn)
    };
    if !placed.is_empty() {
        tracing::info!(
            "spawn: {} entities placed ({})",
            placed.len(),
            if initial { "initial fill" } else { "tick" }
        );
    }
    s.rng = rng;
    world.insert_resource(s);
}

/// Spawns a population's prefab (`id`: a net id taken beforehand) with its decor scale; at runtime
/// (`children`) its `ServerInit` children too — at startup `children::spawn_for_restored` makes
/// what the save lacks.
fn place(world: &mut World, id: Option<NetId>, prefab: u32, tf: Transform, population: u32, w: &Env, children: bool) -> bool {
    let seed = world.resource::<WorldInfo>().seed;
    let scale = decor_scale(world, prefab, tf.position, tf.rotation, seed, w)
        .unwrap_or(Vec3::new(1.0, 1.0, 1.0));
    let Some(e) = spawn_prefab_as(world, id, prefab, tf.position, tf.rotation, scale) else {
        return false;
    };
    if scale != Vec3::new(1.0, 1.0, 1.0) {
        world.entity_mut(e).insert(EntityScale(scale.into()));
        colliders::move_colliders(world, e);
    }
    world.entity_mut(e).insert(Spawnable {
        population,
        prefab,
        position: tf.position,
    });
    crate::lifecycle::server_init(world, e);
    if children {
        crate::children::spawn_for(world, e);
    }
    true
}
