//! `WaterLevel.GetWaterInfo` at a point of the running world ([`WaterQueries`]): the water map and the
//! mainland ocean's waves (`world::water_points`), then the placed `WaterVolume`s.
//! TODO(exact): `WaterSystem.Collision.GetIgnore`, the deep sea's own ocean simulation.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::vanilla::Bounds;

use crate::world::height::TERRAIN_Y;
use crate::world::layers::TerrainLayers;
use crate::world::ocean_waves::Waves;
use crate::world::terrain_meta_maps::height_map;
use crate::world::water_level_port::{WaterInfo, WaterQueries, get_water_info};
use crate::world::water_points;
use crate::world::water_volumes::{self, Volume};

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
        if waves { water_points::sample(self.world, &[pos], Waves::Update)[0].water } else { layers.water_level(pos.x, pos.z) }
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
