//! spawns.json: the `SpawnHandler` component and its spawn population assets.

use serde::Deserialize;
use serde_json::Value;

use crate::Error;
use crate::spawn::{HandlerSettings, PopulationDef, SpawnFilter};

/// `TerrainTopology.Enum`, bit `i` = name `i`.
pub(crate) const TOPOLOGY: [&str; 31] = [
    "Field", "Cliff", "Summit", "Beachside", "Beach", "Forest", "Forestside", "Ocean", "Oceanside", "Decor",
    "Monument", "Road", "Roadside", "Swamp", "River", "Riverside", "Lake", "Lakeside", "Offshore", "Rail",
    "Railside", "Building", "Cliffside", "Mountain", "Clutter", "Alt", "Tier0", "Tier1", "Tier2", "Mainland",
    "Hilltop",
];
/// `TerrainBiome.Enum`.
pub(crate) const BIOME: [&str; 6] = ["Arid", "Temperate", "Tundra", "Arctic", "Jungle", "DeepSea"];
/// `TerrainSplat.Enum`.
const SPLAT: [&str; 8] = ["Dirt", "Snow", "Sand", "Rock", "Grass", "Forest", "Stones", "Gravel"];

#[derive(Debug, Clone, Default)]
pub struct SpawnPopulations {
    pub handler: HandlerSettings,
    /// `SpawnHandler.SpawnPopulations`, file order.
    pub populations: Vec<PopulationDef>,
    /// `SpawnHandler.ConvarSpawnPopulations`, file order (target density = their convar).
    pub convar_populations: Vec<PopulationDef>,
    /// spawnchecks.json beside it (`SpawnHandler.Validate`'s attributes); empty when absent.
    pub checks: std::sync::Arc<super::spawn_checks::SpawnChecks>,
}

impl SpawnPopulations {
    pub fn from_json(json: &str) -> Result<Self, Error> {
        let raw: RawFile = serde_json::from_str(json).map_err(|e| format!("spawns.json: {e}"))?;
        // `NpcRadiusCheckPopulations` entries are "<$type>:<$name>"
        let ids: std::collections::HashMap<String, u32> = raw
            .populations
            .iter()
            .chain(&raw.convar_populations)
            .map(|p| (format!("{}:{}", p.type_name, p.name), p.filename_string_id))
            .collect();
        let defs = |v: Vec<RawPopulation>| -> Result<Vec<PopulationDef>, Error> {
            v.into_iter().map(|p| p.into_def(&ids)).collect()
        };
        Ok(Self {
            handler: raw.handler.into_settings()?,
            populations: defs(raw.populations)?,
            convar_populations: defs(raw.convar_populations)?,
            checks: Default::default(),
        })
    }

    /// `AllSpawnPopulations` (`SpawnHandler.OnEnable`): the plain list, then the convar list.
    pub fn all(&self) -> impl Iterator<Item = &PopulationDef> {
        self.populations.iter().chain(&self.convar_populations)
    }
}

/// A `[Flags]` enum as Unity's `ToString` writes it: comma-separated names, or the raw int.
pub(crate) fn parse_flags(v: &Value, names: &[&str], what: &str) -> Result<i32, Error> {
    if let Some(n) = v.as_i64() {
        return Ok(n as i32);
    }
    let s = v
        .as_str()
        .ok_or_else(|| format!("spawns.json: {what} is {v}"))?;
    let mut bits = 0i32;
    for token in s.split(',').map(str::trim) {
        bits |= match token.parse::<i32>() {
            Ok(n) => n,
            Err(_) => {
                let i = names
                    .iter()
                    .position(|n| *n == token)
                    .ok_or_else(|| format!("spawns.json: unknown {what} {token:?}"))?;
                1 << i
            }
        };
    }
    Ok(bits)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawFile {
    handler: RawHandler,
    #[serde(default)]
    populations: Vec<RawPopulation>,
    #[serde(default)]
    convar_populations: Vec<RawPopulation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawHandler {
    placement_mask: i32,
    placement_check_mask: i32,
    placement_check_height: f32,
    radius_check_mask: i32,
    radius_check_distance: f32,
    bounds_check_mask: i32,
    min_spawns_per_tick: i32,
    max_spawns_per_tick: i32,
    tick_interval: f32,
    #[serde(default)]
    character_spawn: RawFilter,
    #[serde(default)]
    character_spawn_cutoff: f32,
    #[serde(default)]
    jungle_loadouts: Vec<String>,
}

impl RawHandler {
    fn into_settings(self) -> Result<HandlerSettings, Error> {
        let h = self;
        Ok(HandlerSettings {
            character_spawn: h.character_spawn.into_filter()?,
            character_spawn_cutoff: h.character_spawn_cutoff,
            jungle_loadouts: h.jungle_loadouts,
            placement_mask: h.placement_mask as u32,
            placement_check_mask: h.placement_check_mask as u32,
            placement_check_height: h.placement_check_height,
            radius_check_mask: h.radius_check_mask as u32,
            radius_check_distance: h.radius_check_distance,
            bounds_check_mask: h.bounds_check_mask as u32,
            min_spawns_per_tick: h.min_spawns_per_tick,
            max_spawns_per_tick: h.max_spawns_per_tick,
            tick_interval: h.tick_interval,
        })
    }
}

/// A serialized `SpawnFilter` field (`CargoPlane.filter`).
pub fn filter_from_json(v: &Value) -> Result<SpawnFilter, Error> {
    RawFilter::deserialize(v).map_err(|e| format!("SpawnFilter: {e}"))?.into_filter()
}

#[derive(Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct RawFilter {
    splat_type: Value,
    biome_type: Value,
    topology_any: Value,
    topology_all: Value,
    topology_not: Value,
}

impl Default for RawFilter {
    fn default() -> Self {
        Self {
            splat_type: (-1).into(),
            biome_type: (-1).into(),
            topology_any: (-1).into(),
            topology_all: 0.into(),
            topology_not: 0.into(),
        }
    }
}

impl RawFilter {
    fn into_filter(self) -> Result<SpawnFilter, Error> {
        Ok(SpawnFilter {
            splat_type: parse_flags(&self.splat_type, &SPLAT, "SplatType")?,
            biome_type: parse_flags(&self.biome_type, &BIOME, "BiomeType")?,
            topology_any: parse_flags(&self.topology_any, &TOPOLOGY, "TopologyAny")?,
            topology_all: parse_flags(&self.topology_all, &TOPOLOGY, "TopologyAll")?,
            topology_not: parse_flags(&self.topology_not, &TOPOLOGY, "TopologyNot")?,
        })
    }
}

#[derive(Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct RawPopulation {
    #[serde(rename = "$name")]
    name: String,
    #[serde(rename = "$type")]
    type_name: String,
    filename_string_id: u32,
    filter: RawFilter,
    filter_cutoff: f32,
    filter_radius: f32,
    cluster_size_min: i32,
    cluster_size_max: i32,
    cluster_dithering: i32,
    spawn_attempts_initial: i32,
    spawn_attempts_repeating: i32,
    scale_with_large_maps: bool,
    scale_with_spawn_filter: bool,
    scale_with_server_population: bool,
    align_to_normal: bool,
    enforce_population_limits: bool,
    spawn_rate: f32,
    #[serde(rename = "_targetDensity")]
    target_density: f32,
    resource_folder: String,
    resource_list: Vec<Option<String>>,
    max_distance_from_water: f32,
    npc_radius_check_distance: f32,
    npc_radius_check_populations: Vec<String>,
    filter_out_tutorial_islands: bool,
    filter_out_monuments: Vec<Value>,
    population_convar: Option<String>,
    #[serde(rename = "spawnPointType")]
    spawn_point_type: Option<String>,
    #[serde(rename = "prefabWeights")]
    prefab_weights: Option<Vec<RawPrefabWeight>>,
}

#[derive(Deserialize)]
struct RawPrefabWeight {
    name: String,
    count: Option<f32>,
    scale: Option<f32>,
}

impl Default for RawPopulation {
    fn default() -> Self {
        let d = PopulationDef::default();
        Self {
            name: d.name,
            type_name: d.type_name,
            filename_string_id: d.filename_string_id,
            filter: RawFilter::default(),
            filter_cutoff: d.filter_cutoff,
            filter_radius: d.filter_radius,
            cluster_size_min: d.cluster_size_min,
            cluster_size_max: d.cluster_size_max,
            cluster_dithering: d.cluster_dithering,
            spawn_attempts_initial: d.spawn_attempts_initial,
            spawn_attempts_repeating: d.spawn_attempts_repeating,
            scale_with_large_maps: d.scale_with_large_maps,
            scale_with_spawn_filter: d.scale_with_spawn_filter,
            scale_with_server_population: d.scale_with_server_population,
            align_to_normal: d.align_to_normal,
            enforce_population_limits: d.enforce_population_limits,
            spawn_rate: d.spawn_rate,
            target_density: d.target_density,
            resource_folder: d.resource_folder,
            resource_list: Vec::new(),
            max_distance_from_water: d.max_distance_from_water,
            npc_radius_check_distance: d.npc_radius_check_distance,
            npc_radius_check_populations: Vec::new(),
            filter_out_tutorial_islands: d.filter_out_tutorial_islands,
            filter_out_monuments: Vec::new(),
            population_convar: d.population_convar,
            spawn_point_type: None,
            prefab_weights: None,
        }
    }
}

impl RawPopulation {
    fn into_def(self, ids: &std::collections::HashMap<String, u32>) -> Result<PopulationDef, Error> {
        let npc_radius_check_populations = self
            .npc_radius_check_populations
            .iter()
            .map(|n| ids.get(n).copied().ok_or_else(|| format!("{}: NpcRadiusCheckPopulations {n}", self.name)))
            .collect::<Result<_, _>>()?;
        let filter = self.filter.into_filter().map_err(|e| format!("{}: {e}", self.name))?;
        Ok(PopulationDef {
            name: self.name,
            type_name: self.type_name,
            filename_string_id: self.filename_string_id,
            filter,
            filter_cutoff: self.filter_cutoff,
            filter_radius: self.filter_radius,
            cluster_size_min: self.cluster_size_min,
            cluster_size_max: self.cluster_size_max,
            cluster_dithering: self.cluster_dithering,
            spawn_attempts_initial: self.spawn_attempts_initial,
            spawn_attempts_repeating: self.spawn_attempts_repeating,
            scale_with_large_maps: self.scale_with_large_maps,
            scale_with_spawn_filter: self.scale_with_spawn_filter,
            scale_with_server_population: self.scale_with_server_population,
            align_to_normal: self.align_to_normal,
            enforce_population_limits: self.enforce_population_limits,
            spawn_rate: self.spawn_rate,
            target_density: self.target_density,
            resource_folder: self.resource_folder,
            // Unity drops an unresolvable GameObjectRef with a warning (Initialize).
            resource_list: self
                .resource_list
                .into_iter()
                .flatten()
                .filter(|p| !p.is_empty())
                .collect(),
            max_distance_from_water: self.max_distance_from_water,
            npc_radius_check_distance: self.npc_radius_check_distance,
            npc_radius_check_populations,
            filter_out_tutorial_islands: self.filter_out_tutorial_islands,
            filter_out_monuments: self
                .filter_out_monuments
                .iter()
                .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                .collect(),
            population_convar: self.population_convar,
            spawn_point_type: self.spawn_point_type,
            prefab_weights: self.prefab_weights.into_iter().flatten().map(|w| (w.name.to_lowercase(), (w.count, w.scale))).collect(),
        })
    }
}
