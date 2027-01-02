//! The live `SpawnHandler` (`spawn` is the pure port): built at startup over the map's layers,
//! counting the save's spawnables, `EnforceLimits`, the initial fill (skipped when a save
//! loaded — ServerMgr.cs:620-645), then `SpawnTick` ([`tick`]). Only populations whose every
//! prefab is a type the server simulates are run (`skipped`). A recorded world (`rsf.pins`)
//! replaces the fill and the ticks (`pinned`).

pub mod claim;
pub mod collider_pins;
pub mod env;
mod fill;
pub mod fillcheck;
pub mod junkpile;
pub mod pin_live;
mod pin_spawn;
pub mod pinned;
pub mod player_spawn;
pub mod plugin;
pub mod rejoin;
mod rng;
pub mod sidings;
mod spawn_points;
pub mod tick;
mod validate;

use bevy_ecs::prelude::*;
use env::Env;
use fill::place;
pub use fill::fill_populations_command;
pub use rng::SUB_FILL;

use crate::entity::bounds::EntityScale;
use crate::entity::spawn::{Despawned, Spawnable};
use crate::entity::{Networkable, Transform, colliders, kill};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::spawn::decor::{DecorComponent, scale_only};
use crate::spawn::quat::Quat;
use crate::spawn::{SpawnDistribution, SpawnHandler, XorshiftRng};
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
    "MetalDetectorSource",
];

/// Entity types a population spawns in ours' fills only: like [`LIVE`], a recorded world's pins
/// never place them and they stay `skipped_prefabs` (placing rhib.deepsea pins added 3 RHIBs and
/// their crews to life-seconds-s2 that vanilla's window lacks).
const FILL_ONLY: &[&str] = &["BaseVehicle", "HalloweenDungeon", "HotAirBalloon", "SnakeHazard"];

/// Entity types a population spawns only on ours' own ticks: a recorded world (`rsf.pins`) has its
/// NPC and animal pins place them, so for it they stay `skipped_prefabs`.
const LIVE: &[&str] = &["NPCPlayer", "BaseNPC2"];

/// Whether the prefab is an entity type in [`LIVE`].
pub(crate) fn live_only(world: &World, prefab: u32) -> bool {
    world
        .resource::<Prefabs>()
        .get(prefab)
        .is_some_and(|info| LIVE.iter().any(|t| info.is(t)))
}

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
    /// `CharDistribution`: where players spawn ([`player_spawn`]).
    pub characters: SpawnDistribution,
    layers: std::sync::Arc<TerrainLayers>,
    rng: XorshiftRng,
    /// `AllSpawnPopulations` order: the running population of each entry, if any.
    slots: Vec<Option<usize>>,
    checks: std::sync::Arc<crate::truth::spawn_checks::SpawnChecks>,
    /// Populations not run, with the type that stops them.
    pub skipped: Vec<(String, String)>,
    /// The prefabs of the skipped populations and of the [`LIVE`] ones.
    pub skipped_prefabs: Vec<u32>,
}

impl Spawner {
    /// The map's topology/biome/splat (`TerrainMeta`'s maps).
    pub fn layers(&self) -> &TerrainLayers {
        &self.layers
    }
}

/// Builds the spawner and registers the save's spawnables; a fresh world fills in [`initial_fill`].
pub fn init(world: &mut World, defs: SpawnPopulations, layers: TerrainLayers) {
    let prefabs = world.resource::<Prefabs>().clone();
    let checks = defs.checks.clone();
    let known: Vec<(u32, String)> = prefabs.iter().map(|p| (p.id, p.path.clone())).collect();
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>();
    // port: ConvarControlledSpawnPopulation.get_TargetDensity — the convar's value
    let convar_density = |mut d: crate::spawn::PopulationDef| {
        let v = d.population_convar.as_deref().and_then(|n| vars?.get(&n.to_lowercase())?.parse().ok());
        d.target_density = v.unwrap_or(d.target_density);
        d
    };
    let all: Vec<_> = defs
        .populations
        .into_iter()
        .chain(defs.convar_populations.into_iter().map(convar_density))
        .collect();
    let names: Vec<String> = all.iter().map(|d| d.name.clone()).collect();
    let h = &defs.handler;
    let (spawn_filter, cutoff) = (h.character_spawn, h.character_spawn_cutoff);
    let (characters, mut handler) = std::thread::scope(|s| {
        let characters = s.spawn(|| SpawnDistribution::for_characters(&spawn_filter, cutoff, &layers));
        let handler = SpawnHandler::new(defs.handler, all, &known, &layers);
        (characters.join().unwrap_or_else(|e| std::panic::resume_unwind(e)), handler)
    });
    let mut skipped = Vec::new();
    let mut skipped_prefabs = Vec::new();
    handler.populations.retain(|p| {
        let unsimulated = |types: &[&str]| {
            p.prefabs.iter().find_map(|e| {
                let info = prefabs.get(e.id)?;
                (!types.iter().any(|t| info.is(t))).then(|| info.type_name.clone())
            })
        };
        if unsimulated(SIMULATED).is_some() {
            skipped_prefabs.extend(p.prefabs.iter().map(|e| e.id));
        }
        let bad = unsimulated(&[SIMULATED, LIVE, FILL_ONLY].concat());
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
    spawn_points::initialize(world, &mut handler);
    sidings::initialize(world, &mut handler);
    let seed = world.resource::<WorldInfo>().seed;
    let slots = names.iter().map(|n| handler.populations.iter().position(|p| &p.def.name == n)).collect();
    let mut spawner = Spawner {
        handler,
        layers: layers.into(),
        characters,
        rng: XorshiftRng(seed.max(1)),
        slots,
        checks,
        skipped,
        skipped_prefabs,
    };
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
    }
}

#[crate::probe::hit]
/// port: SpawnHandler.InitialSpawn — its populations' half, a fresh world's only: after
/// SpawnMapEntities, before the groups' half (`spawn_group::tick::initial_spawn`).
pub fn initial_fill(world: &mut World) {
    if !world.get_resource::<SpawnPins>().is_some_and(SpawnPins::pins_world) {
        fill::initial(world);
    }
}

/// port: ResourceEntity.InitShared for restored ones — the decor scale. A disk save
/// keeps no scale, so without it a restored tree has the prefab's 1 (spawn populations or not).
/// port: BushEntity.InitShared
#[crate::probe::hit]
pub fn apply_restored_scale(world: &mut World, layers: &TerrainLayers) {
    let (Some(seed), Some(phys)) = (world.get_resource::<WorldInfo>().map(|w| w.seed), world.get_resource::<Physics>().cloned()) else { return };
    let w = Env { phys: &phys, layers, live: None };
    let mut q = world.query::<(Entity, &Networkable, &Transform)>();
    let list: Vec<_> = q
        .iter(world)
        .map(|(e, n, t)| (e, n.id.0, n.prefab_id, *t))
        .collect();
    for (e, id, prefab, tf) in list {
        if let Some(scale) = decor_scale(world, prefab, tf.position, tf.rotation, seed, &w) {
            tracing::debug!("decor scale of {id} (prefab {prefab}) at {:?}: {scale:?}", tf.position);            world.entity_mut(e).insert(EntityScale(scale.into()));
            colliders::move_colliders(world, e);
        }
    }
}

/// port: ResourceEntity.InitShared for one spawned after load (`entity.spawn`, …);
/// a population's spawn and restored ones bring theirs.
/// port: BushEntity.InitShared
#[crate::probe::hit]
pub fn apply_spawned_scale(world: &mut World, e: Entity) {
    // TODO(exact): a scene one's decor starts from its scene scale, not the prefab's
    let scaled = world.get::<EntityScale>(e).is_some() && world.get::<crate::entity::map_spawn::SceneSpawned>(e).is_none();
    if world.contains_resource::<crate::stability::LoadingSave>() || scaled {
        return;
    }
    let (Some(seed), Some(phys), Some(n), Some(tf)) = (
        world.get_resource::<WorldInfo>().map(|w| w.seed),
        world.get_resource::<Physics>().cloned(),
        world.get::<Networkable>(e).map(|n| n.prefab_id),
        world.get::<Transform>(e).copied(),
    ) else {
        return;
    };
    if !world.contains_resource::<TerrainLayers>() {
        return;
    }
    let scale = world.resource_scope(|world, layers: Mut<TerrainLayers>| {
        decor_scale(world, n, tf.position, tf.rotation, seed, &Env { phys: &phys, layers: &layers, live: None })
    });
    if let Some(scale) = scale {
        world.entity_mut(e).insert(EntityScale(scale.into()));
        colliders::move_colliders(world, e);
    }
}

/// A prefab whose InitShared applies a decor scale (ResourceEntity, BushEntity).
pub fn has_decor_scale(info: &crate::truth::PrefabInfo) -> bool {
    (info.is("ResourceEntity") || info.is("BushEntity")) && !info.components.decor.is_empty()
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
    if !has_decor_scale(info) {
        return None;
    }
    let decor: Vec<DecorComponent> = info
        .components
        .decor
        .iter()
        .filter_map(DecorComponent::from_json)
        .collect();
    let root: Vec3 = crate::entity::bounds::prefab_scale(world, prefab).into();
    Some(scale_only(&decor, pos, Quat::euler(rot), root, seed, w))
}

/// port: SpawnHandler.EnforceLimits(bool) — the excess of each limited population killed, first ones first.
/// port: SpawnHandler.EnforceLimits(SpawnPopulationBase,SpawnDistribution)
#[crate::probe::hit]
fn enforce_limits(world: &mut World, saved: &[(Entity, Spawnable)]) {
    for (id, n) in plugin::excess(world, false, 0) {
        let victims: Vec<Entity> = saved
            .iter()
            .filter(|(_, s)| s.population == id)
            .map(|(e, _)| *e)
            .take(n as usize)
            .collect();
        for e in victims {
            // runs before the boot's children::link_restored; vanilla's saved children die with the root
            crate::children::link_restored_under(world, e);
            kill::kill(world, e);
        }
    }
}

/// Despawned spawnables leave their populations (Housekeeping, and before each fill).
pub fn drain_despawned(world: &mut World) {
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
}
