//! A population asset's configuration and its density/rate scaling.

use super::SpawnConvars;
use super::filter::SpawnFilter;

/// A population asset's serialized fields (spawns.json). Defaults are the C# initialisers.
#[derive(Debug, Clone, PartialEq)]
pub struct PopulationDef {
    pub name: String,
    /// `$type`: `DensitySpawnPopulation`, `ConvarControlledSpawnPopulation`, ...
    pub type_name: String,
    /// `Spawnable.population` in saves.
    pub filename_string_id: u32,
    pub filter: SpawnFilter,
    pub filter_cutoff: f32,
    pub filter_radius: f32,
    pub cluster_size_min: i32,
    pub cluster_size_max: i32,
    pub cluster_dithering: i32,
    pub spawn_attempts_initial: i32,
    pub spawn_attempts_repeating: i32,
    pub scale_with_large_maps: bool,
    pub scale_with_spawn_filter: bool,
    pub scale_with_server_population: bool,
    pub align_to_normal: bool,
    pub enforce_population_limits: bool,
    pub spawn_rate: f32,
    /// port: DensitySpawnPopulation.get_TargetDensity — `_targetDensity`, per km²; a convar
    /// population's caller overwrites it with the convar.
    pub target_density: f32,
    pub resource_folder: String,
    pub resource_list: Vec<String>,
    pub max_distance_from_water: f32,
    pub npc_radius_check_distance: f32,
    /// `NpcRadiusCheckPopulations` as `FilenameStringId`s (empty: any brain blocks).
    pub npc_radius_check_populations: Vec<u32>,
    pub filter_out_tutorial_islands: bool,
    pub filter_out_monuments: Vec<String>,
    /// `ConvarControlledSpawnPopulation.PopulationConvar`.
    pub population_convar: Option<String>,
    /// `ConvarControlledSpawnPointPopulation.spawnPointType` (`Motorbike`, `Bicycle`).
    pub spawn_point_type: Option<String>,
    /// Truth `prefabWeights`: lowercase path → (`PrefabParameters.Count`, era-active `PrefabWeight.Scale`).
    pub prefab_weights: std::collections::HashMap<String, (Option<f32>, Option<f32>)>,
}

impl Default for PopulationDef {
    fn default() -> Self {
        Self {
            name: String::new(),
            type_name: String::new(),
            filename_string_id: 0,
            filter: SpawnFilter::default(),
            filter_cutoff: 0.0,
            filter_radius: 0.0,
            cluster_size_min: 1,
            cluster_size_max: 1,
            cluster_dithering: 0,
            spawn_attempts_initial: 20,
            spawn_attempts_repeating: 10,
            scale_with_large_maps: true,
            scale_with_spawn_filter: true,
            scale_with_server_population: false,
            align_to_normal: false,
            enforce_population_limits: true,
            spawn_rate: 1.0,
            target_density: 1.0,
            resource_folder: String::new(),
            resource_list: Vec::new(),
            max_distance_from_water: 0.0,
            npc_radius_check_distance: 0.0,
            npc_radius_check_populations: Vec::new(),
            filter_out_tutorial_islands: false,
            filter_out_monuments: Vec::new(),
            population_convar: None,
            spawn_point_type: None,
            prefab_weights: Default::default(),
        }
    }
}

crate::by_value!(PopulationDef, Self::default(), { type_name => crate::vector::by_value::CLASS });

#[crate::probe::methods]
impl PopulationDef {
    /// Uses`DensitySpawnPopulation.SubFill` (the spawn-point and rail subclasses change only
    /// `GetSpawnPosOverride` here).
    pub fn is_density(&self) -> bool {
        matches!(
            self.type_name.as_str(),
            "DensitySpawnPopulation"
                | "ConvarControlledSpawnPopulation"
                | "ConvarControlledSpawnPointPopulation"
                | "ConvarControlledSpawnPopulationRail"
        )
    }

    /// port: DensitySpawnPopulation.AnyBlockingNpcInRadius — a `BaseNPC2` brain within
    /// `NpcRadiusCheckDistance`, of a listed population when any are listed.
    #[crate::probe::hit]
    pub fn any_blocking_npc_in_radius(&self, world: &dyn super::SpawnWorld, pos: crate::math::Vec3) -> bool {
        let brains = world.brains_in_sphere(pos, self.npc_radius_check_distance);
        if self.npc_radius_check_populations.is_empty() {
            return !brains.is_empty();
        }
        brains.iter().flatten().any(|p| self.npc_radius_check_populations.contains(p))
    }

    /// port: DensitySpawnPopulation.GetSpawnPosOverride — the base's `true` is `!rejecting_override()`.
    /// Whether `GetSpawnPosOverride` rejects every sample without drawing, as vanilla's rail override
    /// does with no `TrainTrackSpline.SidingSplines` (spawn-point populations: [`super::spawn_point_pop`]).
    /// TODO: the sidings (and the rail SubFill's per-siding engine pass).
    #[crate::probe::hit]
    pub fn rejecting_override(&self) -> bool {
        self.type_name == "ConvarControlledSpawnPopulationRail"
    }

    pub fn is_spawn_point(&self) -> bool {
        self.type_name == "ConvarControlledSpawnPointPopulation"
    }

    fn density_scale(&self, c: &SpawnConvars, players: u32) -> f32 {
        if self.scale_with_server_population {
            c.player_lerp(c.min_density, c.max_density, players)
        } else {
            c.max_density
        }
    }

    /// port: DensitySpawnPopulation.GetCurrentSpawnDensity — per m².
    #[crate::probe::hit]
    pub fn current_spawn_density(&self, c: &SpawnConvars, players: u32) -> f32 {
        self.target_density * self.density_scale(c, players) * 1e-6
    }

    /// port: DensitySpawnPopulation.GetMaximumSpawnDensity
    #[crate::probe::hit]
    pub fn maximum_spawn_density(&self, c: &SpawnConvars, players: u32) -> f32 {
        2.0 * self.target_density * self.density_scale(c, players) * 1e-6
    }

    /// port: SpawnPopulationBase.GetCurrentSpawnRate
    #[crate::probe::hit]
    pub fn current_spawn_rate(&self, c: &SpawnConvars, players: u32) -> f32 {
        if self.scale_with_server_population {
            self.spawn_rate * c.player_lerp(c.min_rate, c.max_rate, players)
        } else {
            self.spawn_rate * c.max_rate
        }
    }
}
