//! A recording's population-spawned colliders for runs that don't fill populations (the event
//! world checks): vanilla's `rsf.dumptype <Type>` poses (`[rsf-tap] typed` lines) placed as
//! colliders only, on the scenario frame its spawn log (`det-spawns.jsonl`) has them spawn.
//! Dive sites are what the heli's seabed sweeps hit (docs/server/HELI.md § Physics).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use crate::physics::Physics;
use crate::scenario::Scenario;

#[derive(Debug, Clone, PartialEq)]
pub struct ColliderPin {
    pub frame: u32,
    pub id: u64,
    pub prefab: u32,
    pub pos: PVec3,
    pub rot: Quat,
    pub scale: PVec3,
}

/// Pins not yet placed, latest frame first.
#[derive(Resource, Debug, Default)]
pub struct ColliderPins(pub Vec<ColliderPin>);

fn hex(s: &str) -> Option<f32> {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).ok().map(f32::from_bits)
}

/// `typed <id> <prefab> <pos> <rot xyzw> <scale>` (bits); spawn frames from `spawns` (an id's
/// `"ev":"spawn"` record), else 0.
fn parse(log: &str, spawns: &str) -> Vec<ColliderPin> {
    let frames: std::collections::HashMap<u64, u32> = spawns
        .lines()
        .filter(|l| l.contains("\"ev\":\"spawn\""))
        .filter_map(|l| {
            let v: serde_json::Value = serde_json::from_str(l).ok()?;
            Some((v["id"].as_u64()?, u32::try_from(v["f"].as_i64()?).ok()?))
        })
        .collect();
    let mut pins: Vec<ColliderPin> = Vec::new();
    for line in log.lines() {
        let Some(rest) = line.split_once("[rsf-tap] typed ").map(|x| x.1) else { continue };
        let w: Vec<&str> = rest.split_whitespace().collect();
        let (Some(id), Some(prefab)) = (w.first().and_then(|s| s.parse().ok()), w.get(1).and_then(|s| s.parse().ok())) else { continue };
        let f: Vec<f32> = w[2..].iter().filter_map(|s| hex(s)).collect();
        if f.len() < 10 || pins.iter().any(|p| p.id == id) {
            continue;
        }
        pins.push(ColliderPin {
            frame: frames.get(&id).copied().unwrap_or(0),
            id,
            prefab,
            pos: rsf_physics::v3(f[0], f[1], f[2]),
            rot: rsf_physics::quat(f[3], f[4], f[5], f[6]),
            scale: rsf_physics::v3(f[7], f[8], f[9]),
        });
    }
    pins.sort_by_key(|p| (std::cmp::Reverse(p.frame), std::cmp::Reverse(p.id)));
    pins
}

impl ColliderPins {
    /// A run's server.log text and det-spawns.jsonl (in `dir`); `None` without `typed` lines.
    pub fn load(log: &str, dir: &std::path::Path) -> Option<Self> {
        let spawns = std::fs::read_to_string(dir.join("det-spawns.jsonl")).unwrap_or_default();
        let pins = parse(log, &spawns);
        (!pins.is_empty()).then_some(Self(pins))
    }
}

/// Each frame, after the scenario's steps: the pins due by now.
pub fn frame(world: &mut World) {
    let Some(f) = world.get_resource::<Scenario>().map(|s| s.tags().1) else { return };
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return };
    let Some(mut pins) = world.get_resource_mut::<ColliderPins>() else { return };
    while pins.0.last().is_some_and(|p| p.frame <= f) {
        let p = pins.0.pop().unwrap();
        let mut parts = Vec::new();
        phys.library.instantiate_stage(p.prefab, p.pos, p.rot, p.scale, crate::entity::colliders::owner(crate::entity::NetId(p.id)), 0, &mut parts);
        for c in parts {
            phys.world.add_dynamic(c);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_typed_lines_with_spawn_frames() {
        let log = "[rsf-tap] typed 5136 1429756914 0x43e3cb93 0xc247f6a0 0xc39d7f86 0x00000000 0x3f797901 0x00000000 0xbe65c2db 0x3f800000 0x3f800000 0x3f800000\n\
                   [rsf-tap] typed 5136 1429756914 0x43e3cb93 0xc247f6a0 0xc39d7f86 0x00000000 0x3f797901 0x00000000 0xbe65c2db 0x3f800000 0x3f800000 0x3f800000\n";
        let spawns = r#"{"ev":"spawn","f":1932,"id":5136,"prefab":1429756914}"#;
        let pins = super::parse(log, spawns);
        assert_eq!(pins.len(), 1);
        assert_eq!((pins[0].frame, pins[0].prefab, pins[0].pos.x.to_bits(), pins[0].rot.w.to_bits()), (1932, 1429756914, 0x43e3cb93, 0xbe65c2db));
    }
}
