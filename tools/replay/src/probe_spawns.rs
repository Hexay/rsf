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
const CREATE: &str = "GameManager.CreateEntity";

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
/// time, else its first probe record's ([`first_records`]; its contents' uids follow it), an unseen
/// spawn is added.
pub fn merge(world: &mut Vec<Value>, recs: &[Rec], origin: f64, uid_base: u64, names: &Names) {
    let mut at: HashMap<u64, usize> = HashMap::new();
    for (i, p) in world.iter().enumerate() {
        if let Some(u) = p["uid"].as_u64() {
            at.insert(u, i);
        }
    }
    let mut first = first_records(recs, origin, uid_base);
    let earlier = |world: &mut Vec<Value>, i: usize, t: f64| {
        if world[i]["at"].as_f64().is_some_and(|seen| t < seen) {
            world[i]["at"] = Value::from(t);
        }
    };
    for pin in spawns(recs, origin, uid_base, names) {
        first.remove(&pin.uid);
        match (at.get(&pin.uid), pin.at) {
            (Some(&i), Some(t)) => earlier(world, i, t),
            (Some(_), None) => {}
            (None, _) => world.extend(serde_json::to_value(&pin).ok()),
        }
    }
    for (uid, t) in first {
        if let Some(&i) = at.get(&uid) {
            earlier(world, i, t);
        }
    }
}

/// The newest uid a probe record names before `origin`: alive before the window, so a uid base.
pub fn last_uid_before(recs: &[Rec], origin: f64) -> Option<u64> {
    recs.iter().filter(|r| r.t < origin).filter_map(|r| r.ent).max()
}

/// Each uid after `uid_base`'s first probe record (pins' clock), kept only inside a capped
/// `CreateEntity` second: that spawn has no record for [`spawns`], but its `ServerInit`s still say
/// when. Elsewhere the wire's time stands (probe and wire clocks differ by ms; moving it lost).
fn first_records(recs: &[Rec], origin: f64, uid_base: u64) -> HashMap<u64, f64> {
    let caps: Vec<(f64, f64)> = recs.iter().filter(|r| r.capped && r.f == CREATE).map(|r| (r.t, r.cap_end)).collect();
    let mut out: HashMap<u64, f64> = HashMap::new();
    for r in recs.iter().filter(|r| r.t >= origin) {
        if let Some(uid) = r.ent.filter(|&u| u > uid_base) {
            out.entry(uid).and_modify(|x| *x = x.min(r.t - origin)).or_insert(r.t - origin);
        }
    }
    out.retain(|_, t| caps.iter().any(|&(a, b)| (a - origin..=b - origin).contains(t)));
    out
}

/// The root spawns after `uid_base`, on the pins' clock (seconds after `origin`).
fn spawns(recs: &[Rec], origin: f64, uid_base: u64, names: &Names) -> Vec<WorldPin> {
    let mut out = Vec::new();
    for (i, r) in recs.iter().enumerate() {
        if r.f != CREATE || r.depth != 0 || r.t < origin {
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
            sunk: false,
            unsaved: false,
            snapshot: String::new(),
            children: Vec::new(),
            population: None,
            group_spawn: false,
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
