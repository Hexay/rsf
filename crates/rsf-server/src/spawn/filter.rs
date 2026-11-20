//! `SpawnFilter`: topology/biome/splat masks scored against the terrain layers.

use crate::world::layers::{Axis, TerrainLayers};

/// Masks are `TerrainTopology`/`TerrainBiome`/`TerrainSplat` bits; -1 is everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnFilter {
    pub splat_type: i32,
    pub biome_type: i32,
    pub topology_any: i32,
    pub topology_all: i32,
    pub topology_not: i32,
}

impl Default for SpawnFilter {
    fn default() -> Self {
        Self {
            splat_type: -1,
            biome_type: -1,
            topology_any: -1,
            topology_all: 0,
            topology_not: 0,
        }
    }
}

impl SpawnFilter {
    /// port: SpawnFilter.GetFactor(Vector3,bool,float)
    #[crate::probe::hit]
    pub fn factor_world(&self, layers: &TerrainLayers, x: f32, z: f32) -> f32 {
        self.factor(layers, layers.normalize(x), layers.normalize(z))
    }

    /// port: SpawnFilter.GetFactor(float,float,bool,float) — `checkTopologyRadius` 0 only.
    #[crate::probe::hit]
    pub fn factor(&self, layers: &TerrainLayers, norm_x: f32, norm_z: f32) -> f32 {
        self.factor_axes(layers, layers.axis(norm_x), layers.axis(norm_z))
    }

    /// [`Self::factor`] at a point resolved per axis (a grid resolves each row and column once).
    pub fn factor_axes(&self, layers: &TerrainLayers, x: Axis, z: Axis) -> f32 {
        // TODO: TerrainMeta.PlacementMap.GetBlocked (monument placement blockers) — never blocked.
        let (any, all, not) = (self.topology_any, self.topology_all, self.topology_not);
        // An empty TopologyAny only logs in vanilla and then skips the topology test.
        if any != 0 && (any != -1 || all != 0 || not != 0) {
            let t = layers.topology_axes(x, z);
            if any != -1 && t & any == 0 {
                return 0.0;
            }
            if not != 0 && t & not != 0 {
                return 0.0;
            }
            if all != 0 && t & all != all {
                return 0.0;
            }
        }
        if !matches!(self.biome_type, 0 | -1)
            && layers.biome_max_type_axes(x, z, -1) & self.biome_type == 0
        {
            return 0.0;
        }
        if !matches!(self.splat_type, 0 | -1) {
            return layers.splat_axes(x, z, self.splat_type);
        }
        1.0
    }

    /// port: SpawnFilter.Test(float,float)
    #[crate::probe::hit]
    pub fn test(&self, layers: &TerrainLayers, norm_x: f32, norm_z: f32) -> bool {
        self.factor(layers, norm_x, norm_z) > 0.5
    }
}
