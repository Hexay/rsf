//! The weather-map kernel inputs: each noise layer as the kernel's vectors, with the coverage
//! layers' offsets replaced by VolumeClouds.NoiseOffsets.Random(weather seed) as the client
//! does in normal weather (the instability layer keeps its own). Four maps: the previous and
//! target weather's cloud and cirrus maps, faded by `_LerpT`. Key prefixes: `` (target),
//! `prev:`, `cirrus:`, `cirrus_prev:`.

use super::globals::Globals;
use rsf_assets::sky::clouds::{CloudConfig, NoiseLayer};

/// port: VolumeClouds.NoiseOffsets.Random — base, detail perlin, detail worley offsets.
pub fn noise_offsets(mut seed: u32) -> [[f32; 2]; 3] {
    let mut draw = || {
        seed = seed.wrapping_add(1);
        let mut x = seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as f32 * 2.328_306_4e-10 * 200.0 - 100.0
    };
    std::array::from_fn(|_| [draw(), draw()])
}

/// p0 = floor, ceiling, frequency; p1 = exponent, octaves, rotation; p2 = offset.
fn params(n: &NoiseLayer, offset: Option<[f32; 2]>) -> [[f32; 4]; 3] {
    let [ox, oy] = offset.unwrap_or([n.offset[0], n.offset[1]]);
    [
        [n.floor, n.ceiling, n.frequency[0], n.frequency[1]],
        [n.exponent, n.octaves as f32, n.rotation, 0.0],
        [ox, oy, n.offset[2], 0.0],
    ]
}

/// One map's kernel inputs under `prefix`.
pub fn put(g: &mut Globals, prefix: &str, c: &CloudConfig, seed: Option<u32>) {
    let w = &c.weather;
    let off = seed.map(noise_offsets);
    let o = |i: usize| off.map(|o| o[i]);
    for (name, layer, offset) in [
        ("Instability", &w.instability, None),
        ("CoverageBase", &w.coverage_base, o(0)),
        ("CoverageDetail", &w.coverage_detail_perlin, o(1)),
    ] {
        for (i, v) in params(layer, offset).iter().enumerate() {
            g.insert(format!("{prefix}_{name}ParamsA{i}"), *v);
        }
    }
    let [p0, p1, p2] = params(&w.coverage_detail_worley, o(2));
    g.insert(format!("{prefix}_CoverageDetailWParamsA0"), p0);
    g.insert(format!("{prefix}_CoverageDetailWParamsA1"), [p1[0], p2[0], p2[1], p2[2]]);
    g.insert(format!("{prefix}_NumRadialLayers"), [0.0; 4]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_stay_in_range_and_follow_the_seed() {
        let a = noise_offsets(7);
        assert!(a.iter().flatten().all(|v| (-100.0..=100.0).contains(v)));
        assert_ne!(a, noise_offsets(8));
        // seed 7 + 1 = 8: xorshift32(8) = 0x210108 (worked by hand).
        assert!((a[0][0] - (2_163_976.0 * 2.328_306_4e-10 * 200.0 - 100.0)).abs() < 1e-4);
    }
}
