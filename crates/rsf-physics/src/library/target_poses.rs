//! Reactive target poses (`.targ` sidecar, RSFTRG01) from truth `targetposes.json` (tools/truth
//! `TargetPoseDump.cs`): each ReactiveTarget prefab's colliders with `movableColliderRoot`
//! upright (`SetCollidersUpright`) and knocked down (`SetCollidersKnockedDown`), paired by the
//! bake's part key as `door_poses`; only chains that differ from the baked one are kept.
//! Old readers ignore the file.

use std::collections::HashMap;
use std::io;

use serde_json::Value;

use super::codec::{Reader, bad, put_chain, put_str, put_u32, read_chain};
use super::door_poses::{Key, collider, same_chain, state_chain};
use super::{ColliderLibrary, Part, Trs};

const MAGIC: &[u8; 8] = b"RSFTRG01";

/// (part index, chain) per state, where it differs from the baked chain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetPoses {
    pub upright: Vec<(u32, Vec<Trs>)>,
    pub knocked: Vec<(u32, Vec<Trs>)>,
}

impl TargetPoses {
    /// Part `i`'s chain when (not) knocked down, if it isn't the baked one.
    pub fn pose(&self, i: u32, knocked: bool) -> Option<&[Trs]> {
        let poses = if knocked { &self.knocked } else { &self.upright };
        poses.iter().find(|p| p.0 == i).map(|p| p.1.as_slice())
    }
}

impl ColliderLibrary {
    /// Prefab `id`'s reactive-target poses.
    pub fn target_poses(&self, id: u32) -> Option<&TargetPoses> {
        self.targets.get(&id)
    }

    /// Gives prefab `id` target poses (fixtures; bakes read them from truth).
    pub fn set_target_poses(&mut self, id: u32, poses: TargetPoses) {
        self.targets.insert(id, poses);
    }

    pub fn targets_path(colliders: &std::path::Path) -> std::path::PathBuf {
        colliders.with_extension("targ")
    }
}

/// Per dumped prefab: (id, colliders paired, unpaired).
pub(super) type Pairs = Vec<(u32, usize, usize)>;

pub(super) fn attach(prefabs: &HashMap<u32, Vec<Part>>, keys: &HashMap<u32, Vec<Key>>, text: &str) -> io::Result<(HashMap<u32, TargetPoses>, Pairs)> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, format!("targetposes.json: {m}"));
    let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
    let (mut out, mut pairs) = (HashMap::new(), Vec::new());
    for rec in v["prefabs"].as_array().ok_or_else(|| bad("no prefabs"))? {
        let id = rec["prefabID"].as_u64().ok_or_else(|| bad("no prefabID"))? as u32;
        let (Some(parts), Some(keys)) = (prefabs.get(&id), keys.get(&id)) else { continue };
        let (mut tp, mut paired) = (TargetPoses::default(), 0);
        for c in rec["colliders"].as_array().into_iter().flatten() {
            let Some(i) = collider(c).and_then(|d| parts.iter().zip(keys).position(|(p, k)| d.is(k, p))) else { continue };
            paired += 1;
            for (name, poses) in [("upright", &mut tp.upright), ("knocked", &mut tp.knocked)] {
                let chain = state_chain(c, name).ok_or_else(|| bad(&format!("prefab {id}: no {name} chain")))?;
                if !same_chain(&chain, &parts[i].chain) {
                    poses.push((i as u32, chain));
                }
            }
        }
        pairs.push((id, paired, parts.len() - paired));
        if tp != TargetPoses::default() {
            out.insert(id, tp);
        }
    }
    pairs.sort_unstable();
    Ok((out, pairs))
}

pub(super) fn encode(build: &str, targets: &HashMap<u32, TargetPoses>) -> Vec<u8> {
    let mut w = MAGIC.to_vec();
    put_str(&mut w, build);
    let mut ids: Vec<u32> = targets.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        put_u32(&mut w, id);
        for poses in [&targets[&id].upright, &targets[&id].knocked] {
            put_u32(&mut w, poses.len() as u32);
            for (i, chain) in poses {
                put_u32(&mut w, *i);
                put_chain(&mut w, chain);
            }
        }
    }
    w
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, TargetPoses>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a target sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let state = |r: &mut Reader| (0..r.u32()?).map(|_| Ok((r.u32()?, read_chain(r)?))).collect::<io::Result<Vec<_>>>();
        let upright = state(&mut r)?;
        let knocked = state(&mut r)?;
        out.insert(id, TargetPoses { upright, knocked });
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the target poses"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::PartShape;
    use crate::math::{Quat, quat, v3};

    const DUMP: &str = r#"{"prefabs":[{"prefabID":7,"colliders":[
      {"type":"BoxCollider","names":[["root",0,1],["plate",0,1]],"ordinal":0,"layer":0,"center":[0,0,0],"size":[1,1,0.1],"states":{
        "upright":{"enabled":true,"chain":[{"p":[0,0.5,0],"r":[0,0,0,1],"s":[1,1,1]},{"p":[0,0.5,0],"r":[0,0,0,1],"s":[1,1,1]}]},
        "knocked":{"enabled":true,"chain":[{"p":[0,0.5,0],"r":[-0.4617486,0,0,0.8870108],"s":[1,1,1]},{"p":[0,0.5,0],"r":[0,0,0,1],"s":[1,1,1]}]}}}]}]}"#;

    #[test]
    fn the_knocked_chain_pairs_and_round_trips() -> io::Result<()> {
        let t = |y: f32| Trs { position: v3(0.0, y, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0) };
        let part = Part { layer: 0, exclude_layers: 0, chain: vec![t(0.5), t(0.5)], shape: PartShape::Box { center: v3(0.0, 0.0, 0.0), size: v3(1.0, 1.0, 0.1) } };
        let prefabs = HashMap::from([(7, vec![part])]);
        let keys = HashMap::from([(7, vec![(vec![("root".to_owned(), 0, 1), ("plate".to_owned(), 0, 1)], 0)])]);
        let (targets, pairs) = attach(&prefabs, &keys, DUMP)?;
        assert_eq!(pairs, vec![(7, 1, 0)]);
        let tp = &targets[&7];
        assert!(tp.upright.is_empty(), "upright is the baked chain");
        assert_eq!(tp.pose(0, true).map(|c| c[0].rotation), Some(quat(-0.4617486, 0.0, 0.0, 0.8870108)));
        let (build, back) = decode(&encode("b1", &targets))?;
        assert_eq!((build.as_str(), back), ("b1", targets));
        Ok(())
    }
}
