//! Door swing samples (`.dswp` sidecar, RSFDSW01) from truth `doorsweeps.json` (tools/truth
//! `DoorSweepDump.cs`): per door prefab, each moving part's chain every `dt` seconds through each
//! swing (to open, closed, reversed) as the live animator leaves it, paired by the bake's part key
//! as `door_poses`. Between samples a chain is blended (an approximation of the animator's curves).
//! Old readers ignore the file.

use std::collections::HashMap;
use std::io;

use serde_json::Value;

use super::codec::{Reader, bad, put_chain, put_str, put_u32, read_chain};
use super::door_poses::{DoorState, Key, collider, same_chain, state_chain};
use super::{ColliderLibrary, Part, Trs};
use crate::math::Quat;

const MAGIC: &[u8; 8] = b"RSFDSW01";

/// The dump's swings: name → the end state the swing goes to.
const SWINGS: [(&str, DoorState); 3] = [("open", DoorState::Open), ("close", DoorState::Closed), ("reverse", DoorState::Reverse)];

/// One part's chain at t = k·dt through the swing to `to` (k = 0: the start pose).
#[derive(Clone, Debug, PartialEq)]
pub struct DoorSweep {
    pub to: DoorState,
    pub part: u32,
    pub chains: Vec<Vec<Trs>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DoorSweeps {
    pub dt: f32,
    pub sweeps: Vec<DoorSweep>,
}

impl DoorSweeps {
    /// Part `i`'s chain `t` s into the swing to `to`, blended between the samples either side
    /// (the last one past the end); `None` when the part doesn't move in that swing.
    pub fn sample(&self, i: u32, to: DoorState, t: f32) -> Option<Vec<Trs>> {
        let s = self.sweeps.iter().find(|s| s.part == i && s.to == to)?;
        let x = (t.max(0.0) / self.dt).min((s.chains.len() - 1) as f32);
        let k = x.floor() as usize; // as-ok: clamped above
        let (a, b, f) = (&s.chains[k], &s.chains[(k + 1).min(s.chains.len() - 1)], x - k as f32);
        // on a sample the dumped chain itself, not a renormalised blend
        if f == 0.0 {
            return Some(a.clone());
        }
        Some(a.iter().zip(b).map(|(a, b)| blend(a, b, f)).collect())
    }
}

fn blend(a: &Trs, b: &Trs, f: f32) -> Trs {
    let (qa, mut qb) = (a.rotation, b.rotation);
    if qa.x * qb.x + qa.y * qb.y + qa.z * qb.z + qa.w * qb.w < 0.0 {
        qb = Quat { x: -qb.x, y: -qb.y, z: -qb.z, w: -qb.w };
    }
    let l = |x: f32, y: f32| x + (y - x) * f;
    Trs {
        position: a.position + (b.position - a.position) * f,
        rotation: Quat { x: l(qa.x, qb.x), y: l(qa.y, qb.y), z: l(qa.z, qb.z), w: l(qa.w, qb.w) }.normalized(),
        scale: a.scale + (b.scale - a.scale) * f,
    }
}

impl ColliderLibrary {
    /// Prefab `id`'s door swing samples.
    pub fn door_sweeps(&self, id: u32) -> Option<&DoorSweeps> {
        self.sweeps.get(&id)
    }

    /// Gives prefab `id` swing samples (fixtures; bakes read them from truth).
    pub fn set_door_sweeps(&mut self, id: u32, sweeps: DoorSweeps) {
        self.sweeps.insert(id, sweeps);
    }

    pub fn sweeps_path(colliders: &std::path::Path) -> std::path::PathBuf {
        colliders.with_extension("dswp")
    }
}

/// Per dumped prefab: (id, colliders paired, unpaired dump colliders).
pub(super) type Pairs = Vec<(u32, usize, usize)>;

pub(super) fn attach(prefabs: &HashMap<u32, Vec<Part>>, keys: &HashMap<u32, Vec<Key>>, text: &str) -> io::Result<(HashMap<u32, DoorSweeps>, Pairs)> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, format!("doorsweeps.json: {m}"));
    let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
    let dt = v["dt"].as_f64().ok_or_else(|| bad("no dt"))? as f32;
    let (mut out, mut pairs) = (HashMap::new(), Vec::new());
    for rec in v["prefabs"].as_array().ok_or_else(|| bad("no prefabs"))? {
        let id = rec["prefabID"].as_u64().ok_or_else(|| bad("no prefabID"))? as u32;
        let (Some(parts), Some(keys)) = (prefabs.get(&id), keys.get(&id)) else { continue };
        let (mut ds, mut paired, mut unpaired) = (DoorSweeps { dt, sweeps: Vec::new() }, 0, 0);
        for c in rec["colliders"].as_array().into_iter().flatten() {
            let Some(i) = collider(c).and_then(|d| parts.iter().zip(keys).position(|(p, k)| d.is(k, p))) else {
                unpaired += 1;
                continue;
            };
            paired += 1;
            for (name, to) in SWINGS {
                let chains: Vec<Vec<Trs>> = (0..).map_while(|k| state_chain(c, &format!("{name}@{k}"))).collect();
                if chains.iter().any(|ch| !same_chain(ch, &chains[0])) {
                    ds.sweeps.push(DoorSweep { to, part: i as u32, chains });
                }
            }
        }
        pairs.push((id, paired, unpaired));
        if !ds.sweeps.is_empty() {
            out.insert(id, ds);
        }
    }
    pairs.sort_unstable();
    Ok((out, pairs))
}

pub(super) fn encode(build: &str, sweeps: &HashMap<u32, DoorSweeps>) -> Vec<u8> {
    let mut w = MAGIC.to_vec();
    put_str(&mut w, build);
    let mut ids: Vec<u32> = sweeps.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        let ds = &sweeps[&id];
        put_u32(&mut w, id);
        put_u32(&mut w, ds.dt.to_bits());
        put_u32(&mut w, ds.sweeps.len() as u32);
        for s in &ds.sweeps {
            put_u32(&mut w, s.to as u32);
            put_u32(&mut w, s.part);
            put_u32(&mut w, s.chains.len() as u32);
            s.chains.iter().for_each(|c| put_chain(&mut w, c));
        }
    }
    w
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, DoorSweeps>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a door sweep sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let dt = f32::from_bits(r.u32()?);
        let mut sweeps = Vec::new();
        for _ in 0..r.u32()? {
            let to = DoorState::from_u8(r.u32()? as u8);
            let part = r.u32()?;
            let chains = (0..r.u32()?).map(|_| read_chain(&mut r)).collect::<io::Result<Vec<_>>>()?;
            // an unknown end state (a newer bake's): skipped, as `door_groups` skips its poses
            if let Some(to) = to {
                sweeps.push(DoorSweep { to, part, chains });
            }
        }
        out.insert(id, DoorSweeps { dt, sweeps });
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the door sweeps"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::PartShape;
    use crate::math::{quat, v3};

    const DUMP: &str = r#"{"dt":0.5,"prefabs":[{"prefabID":7,"colliders":[
      {"type":"BoxCollider","names":[["hinge",0,1]],"ordinal":0,"layer":21,"center":[0,0,0],"size":[1,2,0.1],"states":{
        "open@0":{"enabled":true,"chain":[{"p":[0,0,0],"r":[0,0,0,1],"s":[1,1,1]}]},
        "open@1":{"enabled":true,"chain":[{"p":[1,0,0],"r":[0,0.70710677,0,0.70710677],"s":[1,1,1]}]},
        "close@0":{"enabled":true,"chain":[{"p":[1,0,0],"r":[0,0.70710677,0,0.70710677],"s":[1,1,1]}]}}}]}]}"#;

    #[test]
    fn a_swing_pairs_blends_and_round_trips() -> io::Result<()> {
        let rest = Trs { position: v3(0.0, 0.0, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0) };
        let part = Part { layer: 21, exclude_layers: 0, chain: vec![rest], shape: PartShape::Box { center: v3(0.0, 0.0, 0.0), size: v3(1.0, 2.0, 0.1) } };
        let prefabs = HashMap::from([(7, vec![part])]);
        let keys = HashMap::from([(7, vec![(vec![("hinge".to_owned(), 0, 1)], 0)])]);
        let (sweeps, pairs) = attach(&prefabs, &keys, DUMP)?;
        assert_eq!(pairs, vec![(7, 1, 0)]);
        let ds = &sweeps[&7];
        assert_eq!(ds.sweeps.len(), 1, "close has one sample: no movement, not kept");
        assert_eq!(ds.sample(0, DoorState::Open, 0.0).map(|c| c[0]), Some(rest));
        let mid = ds.sample(0, DoorState::Open, 0.25).and_then(|c| c.first().copied()).ok_or_else(|| io::Error::other("no mid sample"))?;
        assert_eq!(mid.position, v3(0.5, 0.0, 0.0));
        let half = (std::f32::consts::PI / 8.0).sin_cos();
        assert!((mid.rotation.y - half.0).abs() < 1e-3 && (mid.rotation.w - half.1).abs() < 1e-3, "45° about y: {:?}", mid.rotation);
        assert_eq!(ds.sample(0, DoorState::Open, 9.0).map(|c| c[0].rotation), Some(quat(0.0, 0.70710677, 0.0, 0.70710677)), "past the end: the last");
        assert_eq!(ds.sample(0, DoorState::Closed, 0.1), None);
        let (build, back) = decode(&encode("b1", &sweeps))?;
        assert_eq!((build.as_str(), back), ("b1", sweeps));
        Ok(())
    }
}
