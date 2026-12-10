//! The strongest biome at a world position, for readers below rsf-server (the collider bake's
//! `BiomeVisuals` pick). The probed port is rsf-server's `world::layers::BiomeMap::max_type`.

use crate::{Map, biome_planes};
use rsf_cast::MonoClamp;

/// `TerrainBiome.COUNT`: a pre-jungle 4-plane layer reads plane 4 as zero.
const PLANES: usize = 5;
/// `TerrainBiome.Temperate`: `BiomeVisuals.OnEnable`'s choice without a biome map.
pub const NO_MAP: i32 = 2;

/// `TerrainMeta.BiomeMap.GetBiomeMaxType(position)` (mask −1) on a procedural map: the
/// `TerrainBiome` bit of the strongest plane at the texel, ties to the later plane.
pub fn biome_max_type(map: &Map, x: f32, z: f32) -> i32 {
    let Some(layer) = map.layer("biome") else { return NO_MAP };
    let Some((planes, res)) = biome_planes(layer.len()) else { return NO_MAP };
    let size = map.world.size as f32;
    let (origin, inv) = (-0.5 * size, 1.0 / size);
    // TerrainMeta.NormalizeX/Z: Mono evaluates in double
    let normalize = |c: f32| ((f64::from(c) - f64::from(origin)) * f64::from(inv)) as f32;
    let index = |n: f32| rsf_cast::f32_i32(n * res as f32).mono_clamp(0, res as i32 - 1) as usize;
    let (ix, iz) = (index(normalize(x)), index(normalize(z)));
    let texel = |p: usize| if p < planes { layer[(p * res + iz) * res + ix] } else { 0 };
    let mut best = (0u8, 0usize);
    for p in 0..PLANES {
        if texel(p) >= best.0 {
            best = (texel(p), p);
        }
    }
    1 << best.1
}
