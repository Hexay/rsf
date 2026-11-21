//! Bone parts (`.bone` sidecar, RSFBON01) from truth `bones.json` (tools/truth `BoneDump.cs`):
//! which parts' GameObjects are `Model` bones (`BaseEntity.FindBoneID(collider.transform)` names
//! them, else `StringPool.closest`), paired by the bake's part key as `door_poses`; and on a Door,
//! which bones sit under a closed / busy collider root (deactivated with it). Old readers ignore it.

use std::collections::HashMap;
use std::io;

use serde_json::Value;

use super::codec::{Reader, bad, put_str, put_u32};
use super::door_poses::{Key, collider};
use super::{ColliderLibrary, Part};

const MAGIC: &[u8; 8] = b"RSFBON01";
pub const CLOSED_ROOT: u8 = 1;
pub const BUSY_ROOT: u8 = 2;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartBones {
    /// (part index, bone `StringPool` id), by part.
    pub parts: Vec<(u32, u32)>,
    /// (bone id, `CLOSED_ROOT` | `BUSY_ROOT`): `BoneDictionary.FindBone`'s transform (a name's first).
    pub roots: Vec<(u32, u8)>,
}

impl ColliderLibrary {
    /// port: BaseEntity.FindBoneID(Transform) (collider.transform) — part `i` of prefab `id`'s bone;
    /// `None` = `StringPool.closest` (no model, or the collider is on no bone).
    pub fn part_bone(&self, id: u32, i: u32) -> Option<u32> {
        self.bones.get(&id)?.parts.iter().find(|p| p.0 == i).map(|p| p.1)
    }

    /// Prefab `id`'s bone parts and door-root bones.
    pub fn bones(&self, id: u32) -> Option<&PartBones> {
        self.bones.get(&id)
    }

    /// Gives prefab `id` bone parts (fixtures; bakes read them from truth).
    pub fn set_bones(&mut self, id: u32, bones: PartBones) {
        self.bones.insert(id, bones);
    }

    pub fn bones_path(colliders: &std::path::Path) -> std::path::PathBuf {
        colliders.with_extension("bone")
    }
}

/// Per dumped prefab with bone colliders: (id, colliders paired, unpaired).
pub(super) type Pairs = Vec<(u32, usize, usize)>;

/// The prefabs' bone parts from `bones.json`.
pub(super) fn attach(prefabs: &HashMap<u32, Vec<Part>>, keys: &HashMap<u32, Vec<Key>>, text: &str) -> io::Result<(HashMap<u32, PartBones>, Pairs)> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, format!("bones.json: {m}"));
    let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
    let (mut out, mut pairs) = (HashMap::new(), Vec::new());
    for rec in v.as_array().ok_or_else(|| bad("not a list"))? {
        let id = rec["prefabID"].as_u64().ok_or_else(|| bad("no prefabID"))? as u32;
        let mut pb = PartBones::default();
        let (mut paired, mut unpaired) = (0, 0);
        for b in rec["bones"].as_array().into_iter().flatten() {
            let hash = b["hash"].as_u64().ok_or_else(|| bad(&format!("prefab {id}: a bone without hash")))? as u32;
            let flags = if b["closedRoot"].as_bool() == Some(true) { CLOSED_ROOT } else { 0 } | if b["busyRoot"].as_bool() == Some(true) { BUSY_ROOT } else { 0 };
            if !pb.roots.iter().any(|r| r.0 == hash) && flags != 0 {
                pb.roots.push((hash, flags));
            }
            for c in b["colliders"].as_array().into_iter().flatten() {
                // a type the bake has no part for (WheelCollider, TerrainCollider): unpaired
                let Some(c) = collider(c) else {
                    unpaired += 1;
                    continue;
                };
                let found = prefabs.get(&id).zip(keys.get(&id)).and_then(|(parts, keys)| parts.iter().zip(keys).position(|(p, k)| c.is(k, p)));
                match found {
                    // a transform listed twice keeps its first name (BoneDictionary.transformDict)
                    Some(i) if !pb.parts.iter().any(|p| p.0 == i as u32) => pb.parts.push((i as u32, hash)),
                    Some(_) => {}
                    None => unpaired += 1,
                }
                paired += usize::from(found.is_some());
            }
        }
        if paired + unpaired > 0 {
            pairs.push((id, paired, unpaired));
        }
        if pb != PartBones::default() {
            pb.parts.sort_unstable();
            out.insert(id, pb);
        }
    }
    pairs.sort_unstable();
    Ok((out, pairs))
}

pub(super) fn encode(build: &str, bones: &HashMap<u32, PartBones>) -> Vec<u8> {
    let mut w = MAGIC.to_vec();
    put_str(&mut w, build);
    let mut ids: Vec<u32> = bones.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        let b = &bones[&id];
        put_u32(&mut w, id);
        put_u32(&mut w, b.parts.len() as u32);
        b.parts.iter().for_each(|&(i, h)| [i, h].into_iter().for_each(|x| put_u32(&mut w, x)));
        put_u32(&mut w, b.roots.len() as u32);
        for &(h, f) in &b.roots {
            put_u32(&mut w, h);
            w.push(f);
        }
    }
    w
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, PartBones>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a bone sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let parts = (0..r.u32()?).map(|_| Ok((r.u32()?, r.u32()?))).collect::<io::Result<_>>()?;
        let roots = (0..r.u32()?).map(|_| Ok((r.u32()?, r.take(1)?[0]))).collect::<io::Result<_>>()?;
        out.insert(id, PartBones { parts, roots });
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the bones"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{PartShape, Trs};
    use crate::math::{Quat, v3};

    const DUMP: &str = r#"[{"prefabID":7,"bones":[
      {"hash":11,"closedRoot":true,"busyRoot":false,"colliders":[{"type":"BoxCollider","names":[["leaf",0,1]],"ordinal":0,"layer":21,"center":[0,1,0],"size":[1,2,0.1],"states":{}}]},
      {"hash":12,"colliders":[{"type":"BoxCollider","names":[["gone",0,1]],"ordinal":0,"layer":21,"center":[0,0,0],"size":[1,1,1],"states":{}}]}]},
      {"prefabID":9,"bones":[{"hash":13}]}]"#;

    #[test]
    fn bone_colliders_pair_by_key_and_round_trip() -> io::Result<()> {
        let leaf = Trs { position: v3(0.5, 0.0, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0) };
        let part = |chain| Part { layer: 21, exclude_layers: 0, chain, shape: PartShape::Box { center: v3(0.0, 1.0, 0.0), size: v3(1.0, 2.0, 0.1) } };
        let prefabs = HashMap::from([(7, vec![part(vec![]), part(vec![leaf])])]);
        let keys = HashMap::from([(7, vec![(vec![], 0), (vec![("leaf".to_owned(), 0, 1)], 0)])]);
        let (bones, pairs) = attach(&prefabs, &keys, DUMP)?;
        assert_eq!(pairs, vec![(7, 1, 1)]);
        assert_eq!(bones[&7], PartBones { parts: vec![(1, 11)], roots: vec![(11, CLOSED_ROOT)] });
        assert!(!bones.contains_key(&9));
        let (build, back) = decode(&encode("b", &bones))?;
        assert_eq!((build.as_str(), back), ("b", bones));
        Ok(())
    }
}
