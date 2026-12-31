//! The mainland's batched water heights: `WaterSystem.GetHeightArray` (Buoyancy) and
//! `WaterLevel.GetWaterLevels(waves: true)` (the players' water factors) take the water map, raised to
//! the ocean and its waves (`ocean_waves`) over Ocean | Oceanside.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::ocean_waves::{self, Ocean, Pick, Waves};
use super::terrain_meta_maps::{height_map, topology_map, water_map};
use super::terrain_meta_port::{TerrainMeta, one_over_size, position};

/// Ocean | Oceanside.
const OCEAN_TOPOLOGY: i32 = 384;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaterPoint {
    pub terrain: f32,
    pub topology: i32,
    pub water: f32,
}

/// port: WaterSystem.GetHeightArray(ref NativeArray,ref NativeArray,ref NativeArray,ref NativeArray,ref NativeArray,bool)
/// A calm sea without the ocean dump or weather.
#[crate::probe::hit]
pub fn sample(world: &World, points: &[Vec3], waves: Waves) -> Vec<WaterPoint> {
    let same: Vec<_> = points.iter().map(|&p| (p, [p.x, p.z])).collect();
    sample_waves_at(world, &same, waves)
}

/// [`sample`] with each point's wave taken at its own `pos` entry (x, z), the rest at the point.
pub fn sample_waves_at(world: &World, points: &[(Vec3, [f32; 2])], waves: Waves) -> Vec<WaterPoint> {
    let (heights, water, topo) = (height_map(world), water_map(world), topology_map(world));
    let meta = TerrainMeta::of(world);
    let sea = ocean_waves::of(world).and_then(|o| Some((o, ocean_waves::pick(world, o, waves)?)));
    let max_level = sea.as_ref().map_or(0.0, |(o, p)| o.max_level(p));
    let ocean = rsf_physics::water::OCEAN_LEVEL;
    let at = |(p, crest): &(Vec3, [f32; 2])| {
        // FillPointData's uv: (p - TerrainMeta.Position) * OneOverSize
        let (u, v) = meta.as_ref().map_or((0.0, 0.0), |m| {
            let (o, s) = (position(m), one_over_size(m));
            ((p.x - o.x) * s.x, (p.z - o.z) * s.z)
        });
        let terrain = heights.map_or(0.0, |h| h.height_from_uv(u, v));
        let topology = topo.map_or(0, |t| t.topology(u, v));
        let h = water.map_or(0.0, |w| w.water_height_fast(u, v));
        let at_sea = h < ocean + max_level && topology & OCEAN_TOPOLOGY != 0;
        let water = if at_sea { h.max(sea.as_ref().map_or(0.0, |(o, pick)| wave(world, o, pick, *p, *crest, terrain)) + ocean) } else { h };
        WaterPoint { terrain, topology, water }
    };
    points.iter().map(at).collect()
}

/// `OceanSimulation.GetHeightBatch` at one point: the wave times `GetHeightAttenuation` of the
/// mainland shore distance and terrain height. Without a shore map `hasTerrainTexturing` reads false:
/// shore 0, no waves.
fn wave(world: &World, ocean: &Ocean, pick: &Pick, p: Vec3, crest: [f32; 2], terrain: f32) -> f32 {
    let shore = world.get_resource::<crate::vehicle::shore_drift::ShoreMap>();
    let d = shore.map_or(0.0, |s| s.0.mainland.coarse_distance([p.x, p.y, p.z]));
    ocean.height_raw(pick, crest[0], crest[1]) * ocean.attenuation(d, terrain)
}
