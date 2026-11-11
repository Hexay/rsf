//! The sea under `TerrainPushback`'s water trace (`GamePhysics.Trace` → `WaterSystem.Trace` →
//! `OceanSimulation.Trace`, straight down). Vanilla's sea has waves even at `weather.ocean_scale 0`
//! (baked spectra, not ported): ours traces the calm plane, unless `WaveHeights` pins vanilla's
//! `OceanSimulation.GetHeight` returns by query point (the world check loads them from the run's
//! probe.jsonl).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::layers::{bit, layer};
use rsf_physics::{Vec3 as PVec3, v3};

const GET_HEIGHT: &str = "Rust.Water5.OceanSimulation.GetHeight";

/// Vanilla's wave height by query point bits.
#[derive(Resource, Debug, Default)]
pub struct WaveHeights(pub HashMap<[u32; 3], f32>);

fn bits(v: &serde_json::Value) -> Option<u32> {
    u32::from_str_radix(v.as_str()?.trim_start_matches("0x"), 16).ok()
}

impl WaveHeights {
    /// The `GetHeight` records of a run's probe.jsonl (none: `None`).
    pub fn load(probe_jsonl: &std::path::Path) -> Option<Self> {
        let text = std::fs::read_to_string(probe_jsonl).ok()?;
        let map: HashMap<[u32; 3], f32> = text
            .lines()
            .filter(|l| l.contains(GET_HEIGHT))
            .filter_map(|l| {
                let r: serde_json::Value = serde_json::from_str(l).ok()?;
                let p = r["v"]["position"].as_array()?;
                Some(([bits(&p[0])?, bits(&p[1])?, bits(&p[2])?], f32::from_bits(bits(&r["v"]["ret"])?)))
            })
            .collect();
        (!map.is_empty()).then_some(WaveHeights(map))
    }
}

/// The trace's hit distance below `origin` within `max` (radius `radius` for the PhysX part).
pub fn trace_down(world: &World, origin: PVec3, radius: f32, max: f32) -> Option<f32> {
    let Some(pins) = world.get_resource::<WaveHeights>() else {
        let ph = world.get_resource::<crate::physics::Physics>()?;
        return ph.game().trace(origin, v3(0.0, -1.0, 0.0), radius, max, bit(layer::WATER), None).map(|h| h.distance);
    };
    // OceanSimulation.Trace's straight-down branch; no record = vanilla's early out (above the waves)
    let y = *pins.0.get(&[origin.x.to_bits(), origin.y.to_bits(), origin.z.to_bits()])?;
    let d = origin.y - y;
    (d * d < max * max).then(|| crate::math::unity::magnitude(v3(0.0, -d, 0.0)))
}
