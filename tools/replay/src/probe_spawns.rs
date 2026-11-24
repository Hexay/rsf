//! Vanilla's population spawns no replayed client saw (a loot barrel respawning out of sight),
//! from its `probe.jsonl`: each top-level `GameManager.CreateEntity` (depth 0: called from the
//! unprobed spawn handlers, not from a probed command or death) paired with the next
//! `BaseEntity.InitEntityLinks` (its `Spawn`, the uid). They take uids in vanilla's sequence, so a
//! window's later ids only line up when ours spawns them too (docs/net/replay/HOW-IT-WORKS.md § How it works (uid sequence)).

use std::collections::HashMap;

use capdiff::names::Names;
use serde_json::Value;

use crate::probes::Rec;
use crate::world::WorldPin;

/// `Spawn` follows `CreateEntity` in the same frame.
const SAME_CALL: f64 = 0.01;

fn f32_bits(v: &Value) -> Option<f32> {
    let hex = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(f32::from_bits)
}

fn floats<const N: usize>(v: Option<&Value>) -> Option<[f32; N]> {
    let a = v?.as_array()?;
    let mut out = [0.0; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = f32_bits(x)?;
    }
    (a.len() == N).then_some(out)
}

/// `Quaternion.eulerAngles` (ZXY), degrees in [0, 360).
fn euler([x, y, z, w]: [f32; 4]) -> [f32; 3] {
    let deg = |r: f32| r.to_degrees().rem_euclid(360.0);
    let ex = (2.0 * (w * x - y * z)).clamp(-1.0, 1.0).asin();
    let ey = (2.0 * (w * y + x * z)).atan2(1.0 - 2.0 * (x * x + y * y));
    let ez = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (x * x + z * z));
    [deg(ex), deg(ey), deg(ez)]
}

/// Into the pins' `world`: a wire pin vanilla spawned before its first snapshot gets the spawn's
/// time (its contents' uids follow it), an unseen spawn is added.
pub fn merge(world: &mut Vec<Value>, recs: &[Rec], origin: f64, uid_base: u64, names: &Names) {
    let mut at: HashMap<u64, usize> = HashMap::new();
    for (i, p) in world.iter().enumerate() {
        if let Some(u) = p["uid"].as_u64() {
            at.insert(u, i);
        }
    }
    for pin in spawns(recs, origin, uid_base, names) {
        match at.get(&pin.uid) {
            Some(&i) => {
                let seen = world[i]["at"].as_f64();
                if seen.is_some_and(|t| pin.at.is_some_and(|s| s < t)) {
                    world[i]["at"] = Value::from(pin.at);
                }
            }
            None => world.extend(serde_json::to_value(&pin).ok()),
        }
    }
}

/// The root spawns after `uid_base`, on the pins' clock (seconds after `origin`).
fn spawns(recs: &[Rec], origin: f64, uid_base: u64, names: &Names) -> Vec<WorldPin> {
    let mut out = Vec::new();
    for (i, r) in recs.iter().enumerate() {
        if r.f != "GameManager.CreateEntity" || r.depth != 0 || r.t < origin {
            continue;
        }
        let Some(path) = r.v.get("strPrefab").and_then(Value::as_str) else { continue };
        let Some(spawn) = recs[i + 1..]
            .iter()
            .take_while(|s| s.t - r.t < SAME_CALL)
            .find(|s| s.f == "BaseEntity.InitEntityLinks")
        else {
            continue;
        };
        let (Some(uid), Some(prefab)) = (spawn.ent, names.id_of(&path.to_lowercase())) else { continue };
        if uid <= uid_base {
            continue;
        }
        let (Some(pos), Some(rot)) = (floats::<3>(r.v.get("pos")), floats::<4>(r.v.get("rot"))) else { continue };
        out.push(WorldPin {
            uid,
            prefab,
            path: path.to_lowercase(),
            pos,
            rot: euler(rot),
            at: Some(r.t - origin),
            sink: None,
            sink_group: Vec::new(),
            unsaved: false,
            snapshot: String::new(),
            children: Vec::new(),
            population: None,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::euler;

    #[test]
    fn euler_reads_a_yaw() {
        let h = (30.0f32 / 2.0).to_radians();
        let [x, y, z] = euler([0.0, h.sin(), 0.0, h.cos()]);
        assert!(x.abs() < 1e-4 && (y - 30.0).abs() < 1e-3 && z.abs() < 1e-4);
    }
}
