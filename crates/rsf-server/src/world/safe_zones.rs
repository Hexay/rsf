//! `TriggerSafeZone.allSafeZones` of the loaded world: truth's `safezones.<size>.<seed>.json`
//! (tools/truth `SafeZoneDump`), each trigger's `bounds.center` and `GetRadius(localScale)`.
//! Without the file the world has none.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SafeZone {
    pub center: Vec3,
    pub radius: f32,
}

#[derive(Resource, Debug, Default)]
pub struct SafeZones(pub Vec<SafeZone>);

fn bits(v: &Value) -> Option<f32> {
    u32::from_str_radix(v.as_str()?, 16).ok().map(f32::from_bits)
}

fn parse(v: &Value) -> Vec<SafeZone> {
    let zones = v.get("safeZones").and_then(Value::as_array).into_iter().flatten();
    zones
        .filter_map(|z| {
            let c = z.get("center")?.as_array()?;
            Some(SafeZone { center: v3(bits(c.first()?)?, bits(c.get(1)?)?, bits(c.get(2)?)?), radius: bits(z.get("radius")?)? })
        })
        .collect()
}

/// The zones of world `size`/`seed` from the truth dir in `cfg.truth`.
pub fn load_world(world: &mut World, size: u32, seed: u32) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join(format!("safezones.{size}.{seed}.json"));
    let zones = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map(|v| parse(&v)).unwrap_or_default();
    world.insert_resource(SafeZones(zones));
}

pub fn load(world: &mut World) {
    let Some((size, seed)) = world.get_resource::<super::WorldInfo>().map(|w| (w.size, w.seed)) else { return };
    load_world(world, size, seed);
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_bits() {
        let v = serde_json::json!({"safeZones": [{"center": ["3f800000", "40000000", "c0400000"], "radius": "42c80000"}]});
        let z = super::parse(&v);
        assert_eq!(z.len(), 1);
        assert_eq!((z[0].center.x, z[0].center.y, z[0].center.z, z[0].radius), (1.0, 2.0, -3.0, 100.0));
    }
}
