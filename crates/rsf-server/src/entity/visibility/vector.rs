//! `NetworkVisibilityGrid` as a method's `this`: the grid ours models ([`VisibilityGrid::vanilla`]),
//! only when each recorded setting the method reaches (`#[methods]` reads; all without them) is the
//! one it hard-codes. `_layers` are unrecorded, built from the sizes.

use rsf_vectors::reason;
use serde_json::Value;

use super::VisibilityGrid;
use crate::vector::{Cx, FromProbe, FromValue};

/// (vanilla field, our field built from it, the value `vanilla()` builds with).
const SETTINGS: &[(&str, &str, f32)] = &[
    ("gridSize", "layers", 16384.0),
    ("baseCellSize", "layers", 32.0),
    ("dynamicDungeonsCellSize", "layers", 200.0),
    ("startID", "start_id", 1024.0),
    ("visibilityRadiusNear", "radius_near", 4.0),
    ("visibilityRadiusFar", "radius_far", 8.0),
    ("visibilityRadiusFar", "offsets", 8.0),
    ("switchTolerance", "switch_tolerance", 20.0),
    ("cavesThreshold", "caves_threshold", -0.5),
    ("tunnelsThreshold", "tunnels_threshold", -20.0),
    ("dynamicDungeonsThreshold", "dungeons_threshold", 1000.0),
    ("dynamicDungeonsInterval", "dungeons_interval", 100.0),
];

impl FromProbe for VisibilityGrid {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        let node = cx.this_node().filter(|n| n.ty == "NetworkVisibilityGrid").ok_or("this: no NetworkVisibilityGrid node")?;
        let reached = |ours: &str| cx.reads.is_none_or(|r| r.contains(&ours));
        for &(field, _, want) in SETTINGS.iter().filter(|s| reached(s.1)) {
            let v: &Value = node.v.get(field).ok_or_else(|| reason::unrecorded(format!("NetworkVisibilityGrid.{field}")))?;
            let got = f32::from_value(v).ok_or_else(|| format!("NetworkVisibilityGrid.{field}: can't decode {v}"))?;
            if got.to_bits() != want.to_bits() {
                return Err(format!("NetworkVisibilityGrid.{field} {got}: ours models {want} only"));
            }
        }
        Ok(Self::vanilla())
    }
}
