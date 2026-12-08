//! A normalized coordinate's texels in each layer, resolved once: a grid walk
//! (`spawn::distribution::base_map_values`) resolves each row and column instead of each cell.
//! The lookups are the float getters' own (`topology`, `max_type`, `splat`).

use super::{SplatMap, TerrainLayers, index};
use crate::math::cast::MonoClamp;

#[derive(Debug, Clone, Copy)]
pub struct Axis {
    topology: usize,
    biome: usize,
    splat: SplatAxis,
}

/// `TerrainSplatMap.GetSplat`'s bilinear taps on one axis (`res - 1` corners).
#[derive(Debug, Clone, Copy)]
pub(super) struct SplatAxis {
    i0: usize,
    i1: usize,
    t: f32,
}

impl SplatMap {
    pub(super) fn axis(&self, norm: f32) -> SplatAxis {
        let last = self.res - 1;
        let f = norm * last as f32;
        let i0 = crate::math::cast::f32_i32(f).mono_clamp(0, last as i32) as usize;
        SplatAxis { i0, i1: (i0 + 1).min(last), t: f - i0 as f32 }
    }

    pub(super) fn splat_axes(&self, x: SplatAxis, z: SplatAxis, mask: i32) -> f32 {
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t.mono_clamp(0.0, 1.0);
        let a = lerp(self.splat_at(x.i0, z.i0, mask), self.splat_at(x.i1, z.i0, mask), x.t);
        let b = lerp(self.splat_at(x.i0, z.i1, mask), self.splat_at(x.i1, z.i1, mask), x.t);
        lerp(a, b, z.t)
    }
}

impl TerrainLayers {
    pub fn axis(&self, norm: f32) -> Axis {
        Axis { topology: index(self.topology.res, norm), biome: index(self.biome.res, norm), splat: self.splat.axis(norm) }
    }

    pub fn topology_axes(&self, x: Axis, z: Axis) -> i32 {
        self.topology.topology_at(x.topology, z.topology)
    }

    /// `TerrainBiomeMap.GetBiomeMaxType` at resolved axes.
    pub fn biome_max_type_axes(&self, x: Axis, z: Axis, mask: i32) -> i32 {
        1 << self.biome.max_index_at(x.biome, z.biome, mask)
    }

    pub fn splat_axes(&self, x: Axis, z: Axis, mask: i32) -> f32 {
        self.splat.splat_axes(x.splat, z.splat, mask)
    }
}
