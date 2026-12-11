//! One chunk's instances: every 1 m cell's layers (`layers::cell`) through every placement's
//! rules (`rules::spots`), each spot set on the terrain and packed for the GPU. Placement is
//! camera-independent; the distance fade and LOD scaling happen in the vertex shader.

use super::data::{Kind, MaterialDef};
use super::layers::MapLayers;
use super::rules::{self, Rule};
use crate::convert;
use bytemuck::{Pod, Zeroable};

/// Chunk side in cells (metres).
pub const CHUNK: i32 = 16;

/// Per-instance vertex data; layout mirrored by `INSTANCE_ATTRIBUTES` and the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct GrassInstance {
    /// Pivot, Bevy world.
    pub pos: [f32; 3],
    /// Yaw, fraction of a turn.
    pub rotation: f32,
    /// Terrain normal's Unity x and z (the up axis is `normalize(x, 1, z)`).
    pub up: [f32; 2],
    pub scale: f32,
    /// The cell's density draw; with `density` and `index` it decides the distance fade.
    pub rand: f32,
    pub density: f32,
    pub index: f32,
    pub distance_scaling: f32,
    /// Linear albedo multiplier, RGBA8.
    pub tint: [u8; 4],
}

/// What placement needs of one placement: its rules and its material's tint inputs.
pub struct PlaceRule {
    pub rule: Rule,
    pub tint: [f32; 3],
    pub tint_range: Option<([f32; 3], [f32; 3])>,
    /// Biome colours (linear) to weight by the pivot's biome mix (splat rocks).
    pub biome_tint: Option<[[f32; 3]; 5]>,
}

impl PlaceRule {
    pub fn new(rule: Rule, m: &MaterialDef, splat_biomes: &[[[f32; 3]; 5]; 8]) -> Self {
        Self {
            rule,
            tint: m.tint,
            tint_range: m.tint_range,
            biome_tint: (m.kind == Kind::Standard)
                .then_some(m.biome_splat)
                .flatten()
                .map(|s| splat_biomes[s]),
        }
    }
}

/// The Core/Foliage vertex shader's per-instance hash (`frac(sin(dot(xz, k)) * 43758.5453)`).
fn instance_hash(x: f32, z: f32) -> f32 {
    ((x * 12.9898 + z * 78.233).sin() * 43_758.547).fract().abs()
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn tint(p: &PlaceRule, layers: &MapLayers, x: f32, z: f32) -> [u8; 4] {
    let mut c = p.tint;
    if let Some((a, b)) = p.tint_range {
        let t = mix3(a, b, instance_hash(x, z));
        c = std::array::from_fn(|i| c[i] * t[i]);
    }
    if let Some(biomes) = &p.biome_tint {
        let w = layers.biome_weights(x, z);
        c = std::array::from_fn(|i| c[i] * (0..5).map(|b| biomes[b][i] * w[b]).sum::<f32>());
    }
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8; // as-ok: render
    [q(c[0]), q(c[1]), q(c[2]), 255]
}

/// Instances per placement for the chunk whose south-west cell is (`x0`, `z0`).
pub fn place_chunk(set: &[PlaceRule], layers: &MapLayers, x0: i32, z0: i32) -> Vec<Vec<GrassInstance>> {
    let mut out: Vec<Vec<GrassInstance>> = set.iter().map(|_| Vec::new()).collect();
    for cz in z0..z0 + CHUNK {
        for cx in x0..x0 + CHUNK {
            let Some(cell) = layers.cell(cx, cz) else { continue };
            let seed = rules::cell_seed(cx, cz);
            for (p, list) in set.iter().zip(out.iter_mut()) {
                let r = &p.rule;
                rules::spots(r, &cell, seed, &mut |s| {
                    let (x, z) = (cx as f32 + s.offset[0], cz as f32 + s.offset[1]);
                    let (h, n) = layers.ground(x, z);
                    let o = r.height_offset;
                    let pivot = [x + n[0] * o, h + n[1] * o, z + n[2] * o];
                    list.push(GrassInstance {
                        pos: convert::position(pivot),
                        rotation: s.rotation,
                        up: [n[0], n[2]],
                        scale: s.scale,
                        rand: s.rand,
                        density: r.density,
                        index: s.index as f32,
                        distance_scaling: r.distance_scaling,
                        tint: tint(p, layers, pivot[0], pivot[2]),
                    });
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_is_48_bytes() {
        assert_eq!(size_of::<GrassInstance>(), 48);
    }

    #[test]
    fn hash_is_a_fraction() {
        for i in 0..100 {
            let h = instance_hash(i as f32 * 3.7 - 200.0, i as f32 * -1.3);
            assert!((0.0..1.0).contains(&h));
        }
    }
}
