//! The weather-map kernel inputs: each noise layer as the kernel's vectors. Four maps: the
//! previous and target weather's cloud and cirrus maps, faded by `_LerpT`. Key prefixes: ``
//! (target), `prev:`, `cirrus:`, `cirrus_prev:`.
//!
//! Offsets as the runtime traces saw them (tools/il2cpp/tracer, 2026-10-25 and -27): the cloud
//! maps' coverage layers get (0, 0, 0), the cirrus maps their config's own. The static reading
//! (NoiseOffsets.Random of the weather seed) never showed up; whether a vanilla server's seeds
//! would make it non-zero is untested, the traces ran against rsf-server.

use super::globals::Globals;
use rsf_assets::sky::clouds::{CloudConfig, NoiseLayer};

/// p0 = floor, ceiling, frequency; p1 = exponent, octaves, rotation; p2 = offset.
fn params(n: &NoiseLayer, offset: Option<[f32; 3]>) -> [[f32; 4]; 3] {
    let [ox, oy, oz] = offset.unwrap_or(n.offset);
    [
        [n.floor, n.ceiling, n.frequency[0], n.frequency[1]],
        [n.exponent, n.octaves as f32, n.rotation, 0.0],
        [ox, oy, oz, 0.0],
    ]
}

/// One map's kernel inputs under `prefix`; `zero_offsets` for the cloud maps (module docs).
pub fn put(g: &mut Globals, prefix: &str, c: &CloudConfig, zero_offsets: bool) {
    let w = &c.weather;
    let coverage = zero_offsets.then_some([0.0; 3]);
    for (name, layer, offset) in [
        ("Instability", &w.instability, None),
        ("CoverageBase", &w.coverage_base, coverage),
        ("CoverageDetail", &w.coverage_detail_perlin, coverage),
    ] {
        for (i, v) in params(layer, offset).iter().enumerate() {
            g.insert(format!("{prefix}_{name}ParamsA{i}"), *v);
        }
    }
    let [p0, p1, p2] = params(&w.coverage_detail_worley, coverage);
    g.insert(format!("{prefix}_CoverageDetailWParamsA0"), p0);
    g.insert(format!("{prefix}_CoverageDetailWParamsA1"), [p1[0], p2[0], p2[1], p2[2]]);
    g.insert(format!("{prefix}_NumRadialLayers"), [0.0; 4]);
}
