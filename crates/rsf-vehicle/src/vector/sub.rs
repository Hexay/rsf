//! A `BaseSubmarine` node ↔ [`Sub`]: inputs, oxygen, depth, `timeSinceLastUsed`, the prefab's rates.

use rsf_vectors::format::f32_val;
use rsf_vectors::{Node, Vector};
use serde_json::Value;

use super::build::{bool_of, f32_of};
use crate::sub::Sub;

pub fn sub_of(n: &Node) -> Result<Sub, String> {
    let f = |k: &str| f32_of(n, k).ok_or_else(|| format!("{k} not recorded"));
    Ok(Sub {
        throttle: f("_throttle")?,
        up_down: f("_upDown")?,
        rudder: f("_rudder")?,
        oxygen: f("_oxygen")?,
        depth: f("curSubDepthY")?,
        last_used: f("timeSinceLastUsed")?,
        primary_fire: bool_of(n, "primaryFireInput").unwrap_or(false),
        prev_primary_fire: bool_of(n, "prevPrimaryFireInput").unwrap_or(false),
        idle_fuel_per_sec: f("idleFuelPerSec")?,
        max_fuel_per_sec: f("maxFuelPerSec")?,
        auto_surface: f("timeUntilAutoSurface")?,
        torpedo_fired: f32_of(n, "timeSinceTorpedoFired").unwrap_or(0.0),
        fail_rpc: f32_of(n, "timeSinceFailRPCSent").unwrap_or(0.0),
        reload_time: f32_of(n, "reloadTime").unwrap_or(1.5),
        ..Sub::default()
    })
}

pub fn sub_fields(s: &Sub) -> Vec<(&'static str, Value)> {
    vec![
        ("_throttle", f32_val(s.throttle)),
        ("_upDown", f32_val(s.up_down)),
        ("_rudder", f32_val(s.rudder)),
        ("_oxygen", f32_val(s.oxygen)),
        ("curSubDepthY", f32_val(s.depth)),
        ("timeSinceLastUsed", f32_val(s.last_used)),
        ("primaryFireInput", Value::Bool(s.primary_fire)),
        ("prevPrimaryFireInput", Value::Bool(s.prev_primary_fire)),
        ("timeSinceTorpedoFired", f32_val(s.torpedo_fired)),
        ("timeSinceFailRPCSent", f32_val(s.fail_rpc)),
    ]
}

/// `curSubDepthY` as `UpdateWaterInfo` left it (the water raycast is physics): `post`, else
/// unchanged from `pre`.
pub fn depth(v: &Vector, ent: u64) -> Option<f32> {
    v.post.node(ent).and_then(|n| f32_of(n, "curSubDepthY")).or_else(|| f32_of(v.pre.node(ent)?, "curSubDepthY"))
}

/// The torpedo storage (`torpedoStorageInstance.uid`) holds an item (it takes only torpedoes).
pub fn torpedo_ammo(v: &Vector, ent: u64) -> Option<bool> {
    let id = v.pre.node(ent)?.v.get("torpedoStorageInstance.uid")?.as_u64().filter(|&id| id != 0)?;
    let items = v.pre.node(id)?.v.get("inventory.itemList.*.amount")?.as_array().map(Vec::len);
    Some(items.unwrap_or(0) > 0)
}
