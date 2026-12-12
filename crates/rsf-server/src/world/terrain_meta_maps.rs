//! `TerrainMeta`'s static map getters over ours' resources, and the batched mesh-height sample
//! (TerrainMeta.cs:40-80, 154-193). Breadth pass: unwired. The engine-only components
//! (`TerrainData`, `AlphaMap`, `Texturing`, `Physics`, `Collision`, `Path`, `TerrainRenderer`)
//! have no counterpart here.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::layers::{BiomeMap, SplatMap, TerrainLayers, TopologyMap};
use super::{HeightMap, WorldInfo};

/// port: TerrainMeta.get_HeightMap
#[crate::probe::hit]
pub fn height_map(world: &World) -> Option<&HeightMap> {
    world.get_resource::<WorldInfo>().map(|w| &w.height)
}

/// port: TerrainMeta.get_TopologyMap
#[crate::probe::hit]
pub fn topology_map(world: &World) -> Option<&TopologyMap> {
    world.get_resource::<TerrainLayers>().map(|l| &l.topology)
}

/// port: TerrainMeta.get_BiomeMap
#[crate::probe::hit]
pub fn biome_map(world: &World) -> Option<&BiomeMap> {
    world.get_resource::<TerrainLayers>().map(|l| &l.biome)
}

/// port: TerrainMeta.get_SplatMap
#[crate::probe::hit]
pub fn splat_map(world: &World) -> Option<&SplatMap> {
    world.get_resource::<TerrainLayers>().map(|l| &l.splat)
}

/// port: TerrainMeta.get_WaterMap
#[crate::probe::hit]
pub fn water_map(world: &World) -> Option<&HeightMap> {
    world.get_resource::<TerrainLayers>().and_then(|l| l.water.as_ref())
}

/// port: TerrainMeta.SampleTerrainMeshHeights — `SampleTerrainMeshHeight` per position; vanilla
/// splits ≥4 batches across threads, which doesn't change the results.
#[crate::probe::hit]
pub fn sample_terrain_mesh_heights(terrain: &rsf_physics::terrain::Terrain, positions: &[Vec3], heights: &mut [f32]) {
    for (h, p) in heights.iter_mut().zip(positions) {
        *h = terrain.mesh_height(p.x, p.z);
    }
}
