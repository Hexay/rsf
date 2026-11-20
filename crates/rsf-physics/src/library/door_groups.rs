//! Door collider groups (`Door.ClosedColliderRoots` / `BusyColliderRoots`): which of a prefab's
//! parts sit under a closed root (active only while neither Open nor Busy) and under a busy root
//! (only while Busy), and the parts' open-state chains (`door_poses`). The `.door` sidecar only
//! adds data: the parts stay in `prefabs` as the prefab has them (the closed pose), old readers
//! ignore it, and without it no prefab has groups. 02 appends the poses; 01 files still load.

use std::collections::{HashMap, HashSet};
use std::io;

use rsf_assets::Value;

use super::ColliderLibrary;
use super::codec::{Reader, bad, put_chain, put_str, put_u32, read_chain};
use super::door_poses::{DoorPose, DoorState};

const MAGIC: &[u8; 8] = b"RSFDOR02";
const MAGIC_V1: &[u8; 8] = b"RSFDOR01";

/// Indices into the prefab's parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DoorGroups {
    pub closed: Vec<u32>,
    pub busy: Vec<u32>,
    /// The chains of parts that move, per end state other than closed.
    pub poses: Vec<DoorPose>,
}

impl DoorGroups {
    /// Part `i`'s chain in `state`, when it moves there.
    pub fn pose(&self, i: u32, state: DoorState) -> Option<&[super::Trs]> {
        self.poses.iter().find(|p| p.part == i && p.state == state).map(|p| p.chain.as_slice())
    }
}

/// The GameObject path ids a `Door` MonoBehaviour names as its closed and busy collider roots;
/// `None` for any other MonoBehaviour or a door with neither.
pub(super) fn door_roots(v: &Value<'_>) -> Option<(HashSet<i64>, HashSet<i64>)> {
    let ids = |k: &str| -> HashSet<i64> {
        let items = v.get(k).and_then(Value::as_array).unwrap_or(&[]);
        items.iter().filter_map(|e| match e {
            Value::Pptr(0, id) if *id != 0 => Some(*id),
            _ => None,
        }).collect()
    };
    let (closed, busy) = (ids("ClosedColliderRoots"), ids("BusyColliderRoots"));
    (!closed.is_empty() || !busy.is_empty()).then_some((closed, busy))
}

impl ColliderLibrary {
    /// Prefab `id`'s door collider groups and poses, when it has any.
    pub fn door_groups(&self, id: u32) -> Option<&DoorGroups> {
        self.doors.get(&id)
    }

    /// Gives prefab `id` collider groups (fixtures; bakes read them from the prefab).
    pub fn set_door_groups(&mut self, id: u32, groups: DoorGroups) {
        self.doors.insert(id, groups);
    }

    pub fn doors_path(colliders: &std::path::Path) -> std::path::PathBuf {
        colliders.with_extension("door")
    }
}

pub(super) fn encode(build: &str, doors: &HashMap<u32, DoorGroups>) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(MAGIC);
    put_str(&mut w, build);
    let mut ids: Vec<u32> = doors.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        let g = &doors[&id];
        put_u32(&mut w, id);
        for list in [&g.closed, &g.busy] {
            put_u32(&mut w, list.len() as u32);
            list.iter().for_each(|&i| put_u32(&mut w, i));
        }
        put_u32(&mut w, g.poses.len() as u32);
        for p in &g.poses {
            put_u32(&mut w, p.part);
            w.push(p.state as u8);
            put_chain(&mut w, &p.chain);
        }
    }
    w
}

/// The sidecar's build and groups.
pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, DoorGroups>)> {
    let mut r = Reader { bytes, at: 0 };
    let v2 = match r.take(8)? {
        m if m == MAGIC => true,
        m if m == MAGIC_V1 => false,
        _ => return Err(bad("not a door-group sidecar (bad magic)")),
    };
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let list = |r: &mut Reader| -> io::Result<Vec<u32>> { (0..r.u32()?).map(|_| r.u32()).collect() };
        let closed = list(&mut r)?;
        let busy = list(&mut r)?;
        let mut poses = Vec::new();
        for _ in 0..if v2 { r.u32()? } else { 0 } {
            let part = r.u32()?;
            let state = DoorState::from_u8(r.take(1)?[0]).ok_or_else(|| bad("unknown door state"))?;
            poses.push(DoorPose { part, state, chain: read_chain(&mut r)? });
        }
        out.insert(id, DoorGroups { closed, busy, poses });
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the door groups"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Trs;
    use crate::math::{Quat, v3};

    #[test]
    fn sidecar_round_trips_and_reads_01() -> io::Result<()> {
        let trs = Trs { position: v3(0.0, 1.0, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0) };
        let pose = DoorPose { part: 1, state: DoorState::Open, chain: vec![trs] };
        let doors = HashMap::from([(7, DoorGroups { closed: vec![0, 2], busy: vec![3, 4, 5], poses: vec![pose] }), (9, DoorGroups::default())]);
        let (build, back) = decode(&encode("26139947", &doors))?;
        assert_eq!((build.as_str(), back), ("26139947", doors));
        assert!(decode(b"RSFRSC01").is_err());
        let mut v1 = MAGIC_V1.to_vec();
        put_str(&mut v1, "26139947");
        [1, 7, 1, 0, 0].into_iter().for_each(|x| put_u32(&mut v1, x));
        let (_, old) = decode(&v1)?;
        assert_eq!(old[&7], DoorGroups { closed: vec![0], busy: Vec::new(), poses: Vec::new() });
        Ok(())
    }
}
