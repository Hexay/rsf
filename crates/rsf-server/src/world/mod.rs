//! The loaded map: what `Approved` advertises and what the World request streams, plus the
//! terrain height used to place players. Vanilla's equivalents are the `World` statics and
//! `TerrainMeta.HeightMap`.

pub mod checksum;
pub mod env_volumes;
pub mod height;
pub mod map_helper_port;
pub mod game_mode_port;
pub mod destroy_outside_monument_port;
pub mod layers;
pub mod map;
pub mod monument_ladders;
pub mod monuments;
pub mod ocean_waves;
pub mod player_checks_port;
pub mod player_water;
pub mod safe_zone_trigger;
pub mod safe_zones;
pub mod sav;
pub mod scene_files;
pub mod shore_map;
pub mod statics_port;
pub mod spawn;
pub mod terrain_maps_port;
pub mod terrain_meta_maps;
pub mod terrain_meta_port;
pub mod water_level_port;
pub mod water_flow;
pub mod water_points;
pub mod water_system_port;
pub mod water_volumes;
pub mod weather_convars;
pub mod weather_convars_fog;
pub mod world_misc_port;
pub mod world_port;

use bevy_ecs::prelude::Resource;
use rsf_proto::generated::protobuf::{PathData, PrefabData};

pub use height::HeightMap;

#[derive(Resource, Debug, Clone)]
pub struct WorldInfo {
    /// `World.Size`, from the map's `WorldData.size`.
    pub size: u32,
    /// `World.Seed`, from the map file name (or `server.seed`).
    pub seed: u32,
    /// `World.Checksum` (`WorldSerialization.Hash`).
    pub checksum: String,
    pub prefabs: Vec<PrefabData>,
    pub paths: Vec<PathData>,
    pub height: HeightMap,
    /// validbounds.<size>.<seed>.json (`runtime::load_world`); None = no file, `worldBounds` unchecked.
    pub valid_bounds: Option<crate::truth::world_bounds::ValidBoundsData>,
}
