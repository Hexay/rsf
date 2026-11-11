//! `SpawnHandler`'s population side: building every distribution and driving the fills.

use super::def::PopulationDef;
use super::filter::SpawnFilter;
use super::population::{Population, SpawnDecision, TrySpawn};
use super::distribution::SpawnDistribution;
use super::{HandlerSettings, SpawnContext, prefabs};
use crate::math::Vec3;
use crate::world::layers::TerrainLayers;

#[derive(Debug, Clone)]
pub struct SpawnHandler {
    pub settings: HandlerSettings,
    /// `AllSpawnPopulations` order: `SpawnPopulations` then `ConvarSpawnPopulations`, density
    /// populations only.
    pub populations: Vec<Population>,
}

impl SpawnHandler {
    /// port: SpawnHandler.UpdateDistributions — `known` is every prefab `(id, path)`.
    #[crate::probe::hit]
    pub fn new(
        settings: HandlerSettings,
        defs: impl IntoIterator<Item = PopulationDef>,
        known: &[(u32, String)],
        layers: &TerrainLayers,
    ) -> Self {
        let defs: Vec<PopulationDef> = defs.into_iter().filter(PopulationDef::is_density).collect();
        let keys: Vec<(SpawnFilter, f32)> = defs.iter().map(|d| (d.filter, d.filter_cutoff)).collect();
        let populations = defs
            .into_iter()
            .zip(SpawnDistribution::for_filters(&keys, layers))
            .enumerate()
            .map(|(i, (def, distribution))| {
                let prefabs = prefabs::resolve(&def, known);
                Population::with_distribution(i, def, prefabs, distribution)
            })
            .collect();
        Self {
            settings,
            populations,
        }
    }

    /// port: SpawnHandler.FillPopulations
    #[crate::probe::hit]
    pub fn fill_populations(
        &mut self,
        ctx: &mut SpawnContext,
        try_spawn: &mut TrySpawn,
    ) -> Vec<SpawnDecision> {
        let mut out = Vec::new();
        for p in &mut self.populations {
            out.extend(p.spawn_initial(ctx, try_spawn));
        }
        out
    }

    /// One `SpawnTick` pass (every `spawn.tick_populations` s): `SpawnRepeating` per population.
    pub fn spawn_tick(
        &mut self,
        ctx: &mut SpawnContext,
        try_spawn: &mut TrySpawn,
    ) -> Vec<SpawnDecision> {
        let mut out = Vec::new();
        for p in &mut self.populations {
            out.extend(p.spawn_repeating(ctx, try_spawn));
        }
        out
    }

    /// port: SpawnHandler.EnforceLimits(bool) — `(population, how many to kill)`; vanilla kills
    /// the first `n` of `FindObjectsByType` (unordered).
    #[crate::probe::hit]
    pub fn enforce_limits(&self, ctx: &SpawnContext, force_all: bool) -> Vec<(usize, i32)> {
        self.populations
            .iter()
            .filter(|p| force_all || p.def.enforce_population_limits)
            .filter_map(|p| {
                let target = p.target_count(ctx.world.layers().size, ctx.convars, ctx.players);
                let excess = p.distribution.count - target;
                (excess > 0).then_some((p.index, excess))
            })
            .collect()
    }

    /// port: SpawnHandler.AddInstance — for spawnables loaded from a save.
    #[crate::probe::hit]
    pub fn add_instance(&mut self, population: usize, prefab_id: u32, pos: Vec3) {
        if let Some(p) = self.populations.get_mut(population) {
            p.distribution.add_instance(prefab_id, pos);
        }
    }

    /// port: SpawnHandler.RemoveInstance — when a population's entity dies.
    #[crate::probe::hit]
    pub fn remove_instance(&mut self, population: usize, prefab_id: u32, pos: Vec3) {
        if let Some(p) = self.populations.get_mut(population) {
            p.distribution.remove_instance(prefab_id, pos);
        }
    }

    /// The population a save's `Spawnable.population` (`FilenameStringId`) names.
    pub fn by_filename_id(&self, id: u32) -> Option<usize> {
        self.populations
            .iter()
            .position(|p| p.def.filename_string_id == id)
    }
}
