//! `WorldView::spawn_populations`'s JSON, as RsfHost/SpawnSync.cs reads it.

use serde::Serialize;

/// One `AllSpawnPopulations` entry with its distribution.
#[derive(Serialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SpawnPopulation {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: String,
    /// `ConvarControlledSpawnPopulation.PopulationConvar`; none for plain density populations.
    pub convar: Option<String>,
    pub count: i32,
    pub density: f32,
    /// `GetTargetCount` at this read.
    pub target: i32,
    pub target_density: f32,
    pub spawn_rate: f32,
    pub cluster_size_min: i32,
    pub cluster_size_max: i32,
    pub scale_with_large_maps: bool,
    pub scale_with_spawn_filter: bool,
    pub scale_with_server_population: bool,
    pub enforce_population_limits: bool,
    pub align_to_normal: bool,
}

/// `AllSpawnPopulations` order.
pub fn populations_json(all: &[SpawnPopulation]) -> String {
    serde_json::to_string(all).unwrap_or_default()
}
