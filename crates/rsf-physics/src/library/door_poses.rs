//! Door end poses (`.door` sidecar, `door_groups`) from the truth dump's `doorposes.json`
//! (tools/truth `DoorPoseDump.cs`): each Door prefab's animator snapped closed, open and reversed,
//! and as a save load leaves it Open (`DoorState::LoadedFirst`/`LoadedCached`), with every
//! non-trigger collider's local chain per state. A baked part pairs with the dump
//! collider of the same key (`RawPart::key`: name path with same-name occurrence and total,
//! collider ordinal), exact by construction; layer and shape must agree too, else it is reported unpaired.

use std::collections::HashMap;
use std::io;

use serde_json::Value;

use super::{DoorGroups, Part, PartShape, Trs};
use crate::math::{Quat, Vec3, quat, v3};

/// A door's end state, as the sidecar stores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DoorState {
    Closed = 0,
    Open = 1,
    /// Open with `Flags.Reserved1` (`Door.canReverseOpen`).
    Reverse = 2,
    /// Restored Open (`PostServerLoad`'s snap) after the nav-gate measure missed the prefab cache.
    LoadedFirst = 3,
    /// Restored Open after a cache hit (`Door.navGateCacheByPrefab`).
    LoadedCached = 4,
}

const STATES: [(&str, DoorState); 5] = [
    ("closed", DoorState::Closed),
    ("open", DoorState::Open),
    ("reverse", DoorState::Reverse),
    ("loadedFirst", DoorState::LoadedFirst),
    ("loadedCached", DoorState::LoadedCached),
];

impl DoorState {
    pub(super) fn from_u8(v: u8) -> Option<DoorState> {
        STATES.into_iter().map(|(_, s)| s).find(|s| *s as u8 == v)
    }
}

/// A part's chain in one state, where it differs from the baked (prefab rest) one.
#[derive(Clone, Debug, PartialEq)]
pub struct DoorPose {
    pub part: u32,
    pub state: DoorState,
    pub chain: Vec<Trs>,
}

/// `RawPart::key`.
pub(super) type Key = (Vec<super::walk::Level>, u8);

pub(super) struct DumpCollider {
    key: Key,
    layer: u8,
    shape: Shape,
    states: Vec<(DoorState, Vec<Trs>)>,
}

#[derive(PartialEq)]
enum Shape {
    Box(Vec3, Vec3),
    Sphere(Vec3, f32),
    Capsule(Vec3, f32, f32, u8),
    Mesh(bool),
}

/// Prefab id → its dump colliders, from `doorposes.json`.
fn read(text: &str) -> io::Result<HashMap<u32, Vec<DumpCollider>>> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, format!("doorposes.json: {m}"));
    let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
    let mut out = HashMap::new();
    for p in v["prefabs"].as_array().ok_or_else(|| bad("no prefabs"))? {
        let id = p["prefabID"].as_u64().ok_or_else(|| bad("no prefabID"))? as u32;
        let colliders = p["colliders"].as_array().ok_or_else(|| bad("no colliders"))?;
        out.insert(id, colliders.iter().map(|c| collider(c).ok_or_else(|| bad(&format!("prefab {id}: a malformed collider")))).collect::<io::Result<_>>()?);
    }
    Ok(out)
}

impl DumpCollider {
    /// The bake's part with this key, layer and shape.
    pub(super) fn is(&self, key: &Key, part: &Part) -> bool {
        &self.key == key && self.layer == part.layer && same_shape(&self.shape, &part.shape)
    }
}

/// A dumped collider record (`DoorPoseDump.Collider`); `states` optional.
pub(super) fn collider(c: &Value) -> Option<DumpCollider> {
    let f = |k: &str| c[k].as_f64().map(|x| x as f32);
    let shape = match c["type"].as_str()? {
        "BoxCollider" => Shape::Box(vec(&c["center"])?, vec(&c["size"])?),
        "SphereCollider" => Shape::Sphere(vec(&c["center"])?, f("radius")?),
        "CapsuleCollider" => Shape::Capsule(vec(&c["center"])?, f("radius")?, f("height")?, c["direction"].as_u64()? as u8),
        "MeshCollider" => Shape::Mesh(c["convex"].as_bool()?),
        _ => return None,
    };
    let level = |l: &Value| Some((l.get(0)?.as_str()?.to_owned(), l.get(1)?.as_u64()? as u16, l.get(2)?.as_u64()? as u16));
    let names = c["names"].as_array()?.iter().map(level).collect::<Option<Vec<_>>>()?;
    let mut states = Vec::new();
    for (name, s) in STATES {
        let Some(st) = c["states"].get(name) else { continue };
        states.push((s, st["chain"].as_array()?.iter().map(trs).collect::<Option<Vec<_>>>()?));
    }
    Some(DumpCollider { key: (names, c["ordinal"].as_u64()? as u8), layer: c["layer"].as_u64()? as u8, shape, states })
}

/// A dumped collider record's chain in state `name` (`states.<name>.chain`).
pub(super) fn state_chain(c: &Value, name: &str) -> Option<Vec<Trs>> {
    c["states"].get(name)?["chain"].as_array()?.iter().map(trs).collect()
}

fn vec(v: &Value) -> Option<Vec3> {
    let a = v.as_array()?;
    Some(v3(a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32))
}

pub(super) fn trs(n: &Value) -> Option<Trs> {
    let r = n["r"].as_array()?;
    let q = |i: usize| r.get(i).and_then(Value::as_f64).map(|x| x as f32);
    Some(Trs { position: vec(&n["p"])?, rotation: quat(q(0)?, q(1)?, q(2)?, q(3)?), scale: vec(&n["s"])? })
}

/// The bake's f32 and the dump's round-trip text of the same value are equal; the slack only
/// absorbs a sign-equivalent quaternion.
pub(super) fn same_chain(a: &[Trs], b: &[Trs]) -> bool {
    let q = |a: Quat, b: Quat| (a.x, a.y, a.z, a.w) == (b.x, b.y, b.z, b.w) || (a.x, a.y, a.z, a.w) == (-b.x, -b.y, -b.z, -b.w);
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.position == y.position && q(x.rotation, y.rotation) && x.scale == y.scale)
}

fn same_shape(s: &Shape, p: &PartShape) -> bool {
    match (s, p) {
        (Shape::Box(c, z), PartShape::Box { center, size }) => c == center && z == size,
        (Shape::Sphere(c, r), PartShape::Sphere { center, radius }) => c == center && r == radius,
        (Shape::Capsule(c, r, h, d), PartShape::Capsule { center, radius, height, direction }) => c == center && r == radius && h == height && d == direction,
        (Shape::Mesh(cv), PartShape::Mesh { convex, .. }) => cv == convex,
        _ => false,
    }
}

/// Per dumped prefab: (id, parts paired, parts unpaired).
pub(super) type Pairs = Vec<(u32, usize, usize)>;

/// Adds each dumped door's poses to `doors` (a door without groups gets an entry of its own).
/// Returns the prefabs with poses and the `Pairs`.
pub(super) fn attach(
    doors: &mut HashMap<u32, DoorGroups>,
    prefabs: &HashMap<u32, Vec<Part>>,
    keys: &HashMap<u32, Vec<Key>>,
    text: &str,
) -> io::Result<(usize, Pairs)> {
    let (mut with, mut pairs) = (0, Vec::new());
    let mut dump: Vec<(u32, Vec<DumpCollider>)> = read(text)?.into_iter().collect();
    dump.sort_unstable_by_key(|(id, _)| *id);
    for (id, colliders) in dump {
        let (Some(parts), Some(keys)) = (prefabs.get(&id), keys.get(&id)) else { continue };
        let (poses, paired) = pair(parts, keys, &colliders);
        pairs.push((id, paired, parts.len() - paired));
        if !poses.is_empty() {
            with += 1;
            doors.entry(id).or_default().poses = poses;
        }
    }
    Ok((with, pairs))
}

/// Per part, the dump collider with its key (layer and shape agreeing): each state, closed too,
/// whose chain differs from the baked one. Also the count of parts paired.
fn pair(parts: &[Part], keys: &[Key], dump: &[DumpCollider]) -> (Vec<DoorPose>, usize) {
    let (mut poses, mut paired) = (Vec::new(), 0);
    for (i, (part, key)) in parts.iter().zip(keys).enumerate() {
        let Some(c) = dump.iter().find(|c| c.is(key, part)) else {
            continue;
        };
        paired += 1;
        for (state, chain) in &c.states {
            if !same_chain(chain, &part.chain) {
                poses.push(DoorPose { part: i as u32, state: *state, chain: chain.clone() });
            }
        }
    }
    (poses, paired)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = r#"{"prefabs":[{"prefabID":7,"colliders":[
      {"type":"BoxCollider","names":[["hinge",0,1]],"ordinal":0,"layer":21,"center":[0,1,0],"size":[1,2,0.1],"states":{
        "closed":{"enabled":true,"chain":[{"p":[0.5,0,0],"r":[0,0,0,1],"s":[1,1,1]}]},
        "open":{"enabled":true,"chain":[{"p":[0.5,0,0],"r":[0,0.70710677,0,0.70710677],"s":[1,1,1]}]}}},
      {"type":"BoxCollider","names":[],"ordinal":0,"layer":21,"center":[0,0,0],"size":[3,0.2,0.2],"states":{
        "closed":{"enabled":true,"chain":[]},"open":{"enabled":true,"chain":[]}}}]}]}"#;

    fn part(center: Vec3, size: Vec3, chain: Vec<Trs>) -> Part {
        Part { layer: 21, exclude_layers: 0, chain, shape: PartShape::Box { center, size } }
    }

    #[test]
    fn the_leaf_pairs_by_key_and_takes_its_open_chain() -> io::Result<()> {
        let hinge = Trs { position: v3(0.5, 0.0, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0) };
        let parts = vec![part(v3(0.0, 0.0, 0.0), v3(3.0, 0.2, 0.2), vec![]), part(v3(0.0, 1.0, 0.0), v3(1.0, 2.0, 0.1), vec![hinge])];
        let hinge = |n: u16| vec![("hinge".to_owned(), n, 1)];
        let keys = HashMap::from([(7, vec![(vec![], 0), (hinge(0), 0)])]);
        let mut doors = HashMap::new();
        let prefabs = HashMap::from([(7, parts)]);
        assert_eq!(attach(&mut doors, &prefabs, &keys, DUMP)?, (1, vec![(7, 2, 0)]));
        let g = &doors[&7];
        assert_eq!(g.poses.len(), 1);
        assert_eq!((g.poses[0].part, g.poses[0].state), (1, DoorState::Open));
        assert_eq!(g.poses[0].chain[0].rotation, quat(0.0, 0.70710677, 0.0, 0.70710677));
        // a wrong key pairs nothing
        let wrong = HashMap::from([(7, vec![(hinge(1), 0), (hinge(0), 1)])]);
        assert_eq!(attach(&mut HashMap::new(), &prefabs, &wrong, DUMP)?.1, vec![(7, 0, 2)]);
        Ok(())
    }
}
