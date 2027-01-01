//! `TerrainTexturing`'s shore map of any world, worked out from its height, water and topology
//! layers as vanilla does at start. See docs/server/VEHICLES-FAMILIES.md § Shore drift.

use rsf_physics::terrain::deep_sea;
use rsf_vehicle::shore::{Shore, ShoreData};

use super::height::{HeightMap, TERRAIN_HEIGHT, TERRAIN_Y};
use super::layers::{TerrainLayers, index};
use crate::math::distance_field;
use crate::math::mathf::{inverse_lerp, lerp};

const DEFAULT_DISTANCE: f32 = 10000.0;
/// Ocean | Oceanside.
const OCEAN: i32 = 0x180;
/// The widest topology disc, metres.
const MAX_RADIUS: f32 = 16.0;
const TILE: usize = 32;

/// Both maps of a fresh start: the deep sea's holds only defaults until islands are placed.
/// `workers`: see [`distance_field::generate_vectors`].
pub fn of_world(seed: u32, heights: &HeightMap, layers: &TerrainLayers, workers: usize) -> Shore {
    let size = (distance_field::closest_power_of_two(heights.res()) >> 1).max(4);
    let half = deep_sea::SIZE * 0.5;
    Shore {
        world_size: crate::math::cast::f32_i32(heights.size()),
        seed,
        deep_center: deep_sea::MIN.map(|m| m + half),
        deep_extents: [half; 3],
        mainland: mainland(size, heights, layers, workers),
        deep: defaults(size >> 1, deep_sea::SIZE, deep_sea::MIN, [1.0 / deep_sea::SIZE; 3], 1.0),
    }
}

/// port: TerrainTexturing.InitializeShoreVector — one map before anything is drawn into it.
#[crate::probe::hit]
fn defaults(size: usize, metres: f32, position: [f32; 3], one_over_size: [f32; 3], w: f32) -> ShoreData {
    ShoreData {
        size,
        distance_scale: metres / size as f32,
        position,
        one_over_size,
        distances: vec![DEFAULT_DISTANCE; size * size],
        vectors: vec![[1.0, 1.0, 1.0, w]; size * size],
    }
}

/// port: TerrainTexturing.GenerateShoreVector(out NativeArray,out NativeArray,bool)
/// inlines: TerrainTexturingJobs.GenSamplePoints.Execute, TerrainTexturingJobs.GenShoreVecBitMapJob.Execute
#[crate::probe::hit]
fn mainland(size: usize, heights: &HeightMap, layers: &TerrainLayers, workers: usize) -> ShoreData {
    let metres = heights.size();
    let (corner, over) = (metres * -0.5, 1.0 / metres);
    let mut map = defaults(size, metres, [corner, TERRAIN_Y, corner], [over, 1.0 / TERRAIN_HEIGHT, over], 0.0);
    let uv = |i: usize| ((corner + (i as f32 + 0.5) * map.distance_scale) - corner) * over;
    let axis: Vec<f32> = (0..size).map(uv).collect();
    let at = |i: usize| (axis[i % size], axis[i / size]);
    let ground: Vec<f32> = (0..size * size).map(|i| heights.height_from_uv(at(i).0, at(i).1)).collect();
    let land: Vec<bool> = (0..size * size)
        .map(|i| {
            let (u, v) = at(i);
            (water_level(layers, u, v) - ground[i]).max(0.0) <= 0.0
        })
        .collect();
    if land.contains(&true) {
        (map.distances, map.vectors) = distance_field::field(size, &land, workers);
    }
    let near_water = tiles_near_water(&axis, over, layers);
    for (i, vector) in map.vectors.iter_mut().enumerate() {
        let (u, v) = at(i);
        let here = layers.topology.topology(u, v);
        // the disc holds its centre: an ocean texel is settled, as is one with no water in reach
        let topology = if here & OCEAN != 0 {
            here
        } else if near_water[i / size / TILE * size.div_ceil(TILE) + i % size / TILE] {
            layers.topology.topology_radius(u, v, over, topology_radius(ground[i]))
        } else {
            continue;
        };
        if let Some(w) = topology_kind(topology) {
            vector[3] = w;
        }
    }
    map
}

/// Per [`TILE`]² texels (`axis`: their uv): water within the largest disc's reach of any of them.
fn tiles_near_water(axis: &[f32], over: f32, layers: &TerrainLayers) -> Vec<bool> {
    let (res, reach) = (layers.topology.res(), over * MAX_RADIUS);
    let spans: Vec<_> = axis.chunks(TILE).map(|t| index(res, t[0] - reach)..=index(res, t[t.len() - 1] + reach)).collect();
    let wet = |x: usize, z: usize| topology_kind(layers.topology.topology_at(x, z)).is_some();
    spans.iter().flat_map(|zs| spans.iter().map(move |xs| zs.clone().any(|z| xs.clone().any(|x| wet(x, z))))).collect()
}

/// port: WaterLevel.GetWaterLevels(ReadOnly,ReadOnly,bool,NativeArray) — `waves` false, on the mainland.
/// inlines: WaterLevelJobs.ApplyMaxHeightsJobIndirect.Execute
#[crate::probe::hit]
fn water_level(layers: &TerrainLayers, u: f32, v: f32) -> f32 {
    let level = layers.water.as_ref().map_or(TERRAIN_Y, |w| w.water_height_by_uv(u, v));
    let at_sea = layers.topology.topology(u, v) & OCEAN != 0;
    if at_sea { level.max(rsf_physics::water::OCEAN_LEVEL) } else { level }
}

/// port: TerrainTexturingJobs.GenTopologyRadiiJob.Execute
#[crate::probe::hit]
fn topology_radius(height: f32) -> f32 {
    lerp(8.0, MAX_RADIUS,inverse_lerp(4.0, 0.0, height))
}

/// port: TerrainTexturingJobs.ProcessTopologyJob.Execute — ocean 1, lake 2, river 3; None: untouched.
#[crate::probe::hit]
fn topology_kind(topology: i32) -> Option<f32> {
    [(OCEAN, 1.0),(0x32000, 2.0), (0xC000, 3.0)].into_iter().find(|(mask, _)| topology & mask != 0).map(|(_, w)| w)
}
