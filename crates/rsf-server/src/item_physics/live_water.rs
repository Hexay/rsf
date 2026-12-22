//! The running world's answers to `WaterLevel.GetWaterInfo` ([`WaterQueries`]): the water map, the
//! mainland ocean's waves and the placed `WaterVolume`s.
//! TODO(exact): `WaterSystem.Collision.GetIgnore`, the deep sea's own ocean simulation.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::vanilla::Bounds;
use rsf_physics::water::OCEAN_LEVEL;

use super::ocean_waves;
use super::water_volumes::{self, Volume};
use crate::world::height::TERRAIN_Y;
use crate::world::layers::TerrainLayers;
use crate::world::terrain_meta_maps::height_map;
use crate::world::water_level_port::{WaterInfo, WaterQueries, get_water_info};

/// Ocean | Oceanside: where `GetWaterLevel` and `GetHeightArray` take the ocean (`384`).
pub(super) const OCEAN_TOPOLOGY: i32 = 384;

/// `GetHeightArray_Native`'s ocean part per point: `OceanSimulation.GetHeightBatch` (the wave times
/// `GetHeightAttenuation` of the mainland shore distance and terrain height) and `MaxLevel()`; a calm
/// sea (0, 0) without the ocean dump or weather. Without a shore map `hasTerrainTexturing` reads
/// false: shore 0, no waves.
pub(super) fn wave_heights(world: &World, all: &[Vec3], terrain: &[f32]) -> (Vec<f32>, f32) {
    let calm = || (vec![0.0; all.len()], 0.0);
    let Some(ocean) = ocean_waves::of(world) else { return calm() };
    let Some(pick) = ocean_waves::pick(world, ocean) else { return calm() };
    let shore = world.get_resource::<crate::vehicle::shore_drift::ShoreMap>();
    let heights = all
        .iter()
        .zip(terrain)
        .map(|(p, &th)| {
            let d = shore.map_or(0.0, |s| s.0.mainland.coarse_distance([p.x, p.y, p.z]));
            ocean.height_raw(&pick, p.x, p.z) * ocean.attenuation(d, th)
        })
        .collect();
    (heights, ocean.max_level(&pick))
}

struct LiveWater<'w> {
    world: &'w World,
    volumes: Vec<Volume>,
}

/// `WaterLevel.GetWaterInfo(pos, waves, volumes)`.
pub fn water_info(world: &mut World, pos: Vec3, waves: bool, volumes: bool) -> WaterInfo {
    let vols = if volumes { water_volumes::collect(world) } else { Vec::new() };
    get_water_info(&LiveWater { world, volumes: vols }, pos, waves, volumes, None)
}

impl WaterQueries for LiveWater<'_> {
    /// `WaterLevel.GetWaterLevel` (waves false: [`TerrainLayers::water_level`]).
    fn water_level(&self, pos: Vec3, waves: bool) -> f32 {
        let Some(layers) = self.world.get_resource::<TerrainLayers>() else { return TERRAIN_Y };
        if !waves {
            return layers.water_level(pos.x, pos.z);
        }
        let level = layers.water.as_ref().map_or(TERRAIN_Y, |m| m.water_height(pos.x, pos.z));
        let (heights, max_level) = wave_heights(self.world, &[pos], &[self.terrain_height(pos).unwrap_or(0.0)]);
        let ocean = layers.topology.topology(layers.normalize(pos.x), layers.normalize(pos.z)) & OCEAN_TOPOLOGY != 0;
        if level < OCEAN_LEVEL + max_level && ocean { level.max(OCEAN_LEVEL + heights[0]) } else { level }
    }

    fn terrain_height(&self, pos: Vec3) -> Option<f32> {
        height_map(self.world).map(|h| h.height(pos.x, pos.z))
    }

    fn volumes_at(&self, pos: Vec3, _: Option<u64>) -> WaterInfo {
        water_volumes::test(&self.volumes, pos).unwrap_or_default()
    }

    fn volumes_in(&self, _: &Bounds, _: Option<u64>) -> WaterInfo {
        unimplemented!("only point queries are wired")
    }

    fn volumes_along(&self, _: Vec3, _: Vec3, _: f32, _: Option<u64>) -> WaterInfo {
        unimplemented!("only point queries are wired")
    }

    fn ignore_at(&self, _: Vec3) -> bool {
        false
    }

    fn ignore_in(&self, _: &Bounds) -> bool {
        false
    }

    fn ignore_along(&self, _: Vec3, _: Vec3, _: f32) -> bool {
        false
    }
}
