//! `WaterLevel.GetWaterInfo` at a point of the running world ([`WaterQueries`]): the water map and the
//! mainland ocean's waves (`world::water_points`), then the placed `WaterVolume`s, but for the map's
//! `WaterVisibilityTrigger`s. TODO(exact): an entity's own triggers, the deep sea's own ocean simulation.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::vanilla::Bounds;

use crate::physics::Physics;
use crate::world::height::TERRAIN_Y;
use crate::world::layers::TerrainLayers;
use crate::world::ocean_waves::Waves;
use crate::world::player_water::ignored_at;
use crate::world::terrain_meta_maps::height_map;
use crate::world::water_level_port::{WaterInfo, WaterQueries, get_water_info, get_water_info_bounds};
use crate::world::water_points;
use crate::world::water_volumes::{self, Volume};

struct LiveWater<'w> {
    world: &'w World,
    volumes: Vec<Volume>,
    reader: Waves,
}

/// `WaterLevel.GetWaterInfo(pos, waves, volumes)` in `ServerMgr.Update`.
pub fn water_info(world: &mut World, pos: Vec3, waves: bool, volumes: bool) -> WaterInfo {
    water_info_for(world, pos, waves, volumes, Waves::Update)
}

/// `WaterLevel.GetWaterInfo(bounds, waves: true, volumes: true)` in a fixed step.
pub fn water_info_in(world: &mut World, bounds: &Bounds) -> WaterInfo {
    let volumes = water_volumes::collect(world);
    get_water_info_bounds(&LiveWater { world, volumes, reader: Waves::FixedStep }, bounds, true, true, None)
}

/// `WaterLevel.GetWaterInfo(pos, waves, volumes)` as `reader` sees the waves.
pub fn water_info_for(world: &mut World, pos: Vec3, waves: bool, volumes: bool, reader: Waves) -> WaterInfo {
    let vols = if volumes { water_volumes::collect(world) } else { Vec::new() };
    get_water_info(&LiveWater { world, volumes: vols, reader }, pos, waves, volumes, None)
}

/// `WaterLevel.Test(pos, waves: false, volumes: false)`.
pub fn under_still_water(world: &World, pos: Vec3) -> bool {
    get_water_info(&LiveWater { world, volumes: Vec::new(), reader: Waves::Update }, pos, false, false, None).is_valid
}

impl WaterQueries for LiveWater<'_> {
    /// `WaterLevel.GetWaterLevel` (waves false: [`TerrainLayers::water_level`]).
    fn water_level(&self, pos: Vec3, waves: bool) -> f32 {
        let Some(layers) = self.world.get_resource::<TerrainLayers>() else { return TERRAIN_Y };
        if waves { water_points::sample(self.world, &[pos], self.reader)[0].water } else { layers.water_level(pos.x, pos.z) }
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

    fn ignore_at(&self, pos: Vec3) -> bool {
        self.world.get_resource::<Physics>().is_some_and(|p| ignored_at(p, pos))
    }

    fn ignore_in(&self, _: &Bounds) -> bool {
        false
    }

    fn ignore_along(&self, _: Vec3, _: Vec3, _: f32) -> bool {
        false
    }
}
