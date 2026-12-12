//! `Spawnable` registration and the `SpawnHandler` / `SpawnPopulationBase` instance lists
//! (Spawnable.cs, SpawnHandler.cs:39-42, 498-500, 613-655, SpawnPopulationBase.cs:215-223).
//! Breadth pass: unwired; `spawn::handler` and `populate` hold the live counts.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::handler::SpawnHandler;
use crate::entity::spawn::Spawnable;

/// port: SpawnHandler.AddInstance — into the population's list and distribution; an unknown
/// population is logged.
#[crate::probe::hit]
pub fn handler_add_instance(h: &mut SpawnHandler, s: &Spawnable) {
    match h.by_filename_id(s.population) {
        Some(i) => h.add_instance(i, s.prefab, s.position),
        None => tracing::warn!("[SpawnHandler] trying to add instance to invalid population: {}", s.population),
    }
}

/// port: SpawnHandler.RemoveInstance
#[crate::probe::hit]
pub fn handler_remove_instance(h: &mut SpawnHandler, s: &Spawnable) {
    match h.by_filename_id(s.population) {
        Some(i) => h.remove_instance(i, s.prefab, s.position),
        None => tracing::warn!("[SpawnHandler] trying to remove instance from invalid population: {}", s.population),
    }
}

/// port: SpawnHandler.FindAll — the live spawnables of a population (`FindObjectsByType` order is
/// unspecified: entity order here).
#[crate::probe::hit]
pub fn find_all(world: &mut World, population: u32) -> Vec<Entity> {
    world
        .query::<(Entity, &Spawnable)>()
        .iter(world)
        .filter(|(_, s)| s.population == population)
        .map(|(e, _)| e)
        .collect()
}

/// port: SpawnHandler.SpawnPopulationBase.ISpawnHandler.ReportAttempt — nothing (the debug
/// sampler's override records it).
#[crate::probe::hit]
pub fn report_attempt(_status: i32, _pos: Vec3) {}

/// `SpawnPopulationBase.spawnables`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PopulationInstances(pub Vec<Entity>);

/// port: SpawnPopulationBase.AddInstance
#[crate::probe::hit]
pub fn population_add_instance(p: &mut PopulationInstances, e: Entity) {
    p.0.push(e);
}

/// port: SpawnPopulationBase.RemoveInstance — the first occurrence.
#[crate::probe::hit]
pub fn population_remove_instance(p: &mut PopulationInstances, e: Entity) {
    if let Some(i) = p.0.iter().position(|&x| x == e) {
        p.0.remove(i);
    }
}

/// `Rust.Application` load flags `Spawnable` reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AppFlags {
    pub is_loading: bool,
    pub is_loading_save: bool,
    pub is_quitting: bool,
}

/// What `Spawnable.Add` does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpawnableAdd {
    Nothing,
    /// `SpawnHandler.AddInstance(this)`.
    AddInstance,
    /// `SpawnHandler.AddRespawn(new SpawnIndividual(prefabID, pos, rot))` — a map-placed saveable.
    AddRespawn,
}

/// The entity facts `Spawnable.Add`'s respawn branch reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RespawnGate {
    pub is_entity: bool,
    pub enable_saving: bool,
    pub sync_position: bool,
    /// A `SpawnPointInstance` with `blockSpawnHandlerRespawns`.
    pub blocks_respawns: bool,
}

/// port: Spawnable.Add — with a population: counted; else a map-load entity registers a respawn.
#[crate::probe::hit]
pub fn add(has_handler: bool, has_population: bool, app: AppFlags, gate: RespawnGate) -> SpawnableAdd {
    if !has_handler {
        return SpawnableAdd::Nothing;
    }
    if has_population {
        return SpawnableAdd::AddInstance;
    }
    if app.is_loading
        && !app.is_loading_save
        && gate.is_entity
        && gate.enable_saving
        && !gate.sync_position
        && !gate.blocks_respawns
    {
        return SpawnableAdd::AddRespawn;
    }
    SpawnableAdd::Nothing
}

/// port: Spawnable.Remove — `RemoveInstance` when there is a handler and a population.
#[crate::probe::hit]
pub fn remove(has_handler: bool, has_population: bool) -> bool {
    has_handler && has_population
}

/// port: Spawnable.OnEnable — `Add` unless a save is loading (`Load` adds then).
#[crate::probe::hit]
pub fn on_enable(app: AppFlags) -> bool {
    !app.is_loading_save
}

/// port: Spawnable.OnDisable — `Remove` unless quitting or loading a save.
#[crate::probe::hit]
pub fn on_disable(app: AppFlags) -> bool {
    !app.is_quitting && !app.is_loading_save
}

/// port: Spawnable.Load — the saved population (by `StringPool` id), then `Add`.
#[crate::probe::hit]
pub fn load(current: Option<u32>, saved_population: Option<u32>) -> Option<u32> {
    saved_population.or(current)
}
