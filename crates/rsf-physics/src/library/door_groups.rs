//! Door collider groups (`Door.ClosedColliderRoots` / `BusyColliderRoots`): which of a prefab's
//! parts sit under a closed root (active only while neither Open nor Busy) and under a busy root
//! (only while Busy), and the parts' open-state chains (`door_poses`). The `.door` sidecar only
//! adds data: the parts stay in `prefabs` as the prefab has them (the closed pose), old readers
//! ignore it, and without it no prefab has groups. 02 appends the poses; 01 files still load.
//! Readers skip poses of unknown states, so new states never break an older binary.

use std::collections::{HashMap, HashSet};
use std::io;

use rsf_assets::Value;

use super::ColliderLibrary;
use super::codec::{Reader, bad, put_chain, put_str, put_u32, read_chain};
use super::door_poses::{DoorPose, DoorState};

const MAGIC: &[u8; 8] = b"RSFDOR02";
const MAGIC_V1: &[u8; 8] = b"RSFDOR01";
const MAGIC_LOADED: &[u8; 8] = b"RSFDLD01";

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

    /// The save-load poses' sidecar (`encode_loaded`).
    pub fn doors_loaded_path(colliders: &std::path::Path) -> std::path::PathBuf {
        colliders.with_extension("dorl")
    }
}

/// Which sidecar a pose goes to: old readers (≤ 71c5f059) error on any state but these three, so
/// the save-load states live in the `.dorl` sidecar they never open.
fn in_door_file(s: DoorState) -> bool {
    matches!(s, DoorState::Closed | DoorState::Open | DoorState::Reverse)
}

/// The `.door` sidecar: groups plus the closed/open/reverse poses.
pub(super) fn encode(build: &str, doors: &HashMap<u32, DoorGroups>) -> Vec<u8> {
    encode_with(MAGIC, build, doors, |_| true, in_door_file)
}

/// The `.dorl` sidecar: only prefabs with save-load poses, empty group lists; `None` when there are none.
pub(super) fn encode_loaded(build: &str, doors: &HashMap<u32, DoorGroups>) -> Option<Vec<u8>> {
    let loaded = |g: &DoorGroups| g.poses.iter().any(|p| !in_door_file(p.state));
    doors.values().any(loaded).then(|| encode_with(MAGIC_LOADED, build, doors, loaded, |s| !in_door_file(s)))
}

fn encode_with(
    magic: &[u8; 8],
    build: &str,
    doors: &HashMap<u32, DoorGroups>,
    prefab: impl Fn(&DoorGroups) -> bool,
    state: fn(DoorState) -> bool,
) -> Vec<u8> {
    let groups = magic != MAGIC_LOADED;
    let mut w = Vec::new();
    w.extend_from_slice(magic);
    put_str(&mut w, build);
    let mut ids: Vec<u32> = doors.iter().filter(|(_, g)| prefab(g)).map(|(id, _)| *id).collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        let g = &doors[&id];
        put_u32(&mut w, id);
        for list in [&g.closed, &g.busy] {
            put_u32(&mut w, if groups { list.len() as u32 } else { 0 });
            list.iter().filter(|_| groups).for_each(|&i| put_u32(&mut w, i));
        }
        let poses: Vec<&DoorPose> = g.poses.iter().filter(|p| state(p.state)).collect();
        put_u32(&mut w, poses.len() as u32);
        for p in poses {
            put_u32(&mut w, p.part);
            w.push(p.state as u8);
            put_chain(&mut w, &p.chain);
        }
    }
    w
}

/// Appends the `.dorl` poses to the `.door` groups (a prefab only there gets empty group lists).
pub(super) fn merge_loaded(doors: &mut HashMap<u32, DoorGroups>, loaded: HashMap<u32, DoorGroups>) {
    for (id, g) in loaded {
        doors.entry(id).or_default().poses.extend(g.poses);
    }
}

/// A sidecar's build, groups, and how many poses had a state this reader doesn't know (skipped).
pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, DoorGroups>, usize)> {
    let mut r = Reader { bytes, at: 0 };
    let v2 = match r.take(8)? {
        m if m == MAGIC || m == MAGIC_LOADED => true,
        m if m == MAGIC_V1 => false,
        _ => return Err(bad("not a door-group sidecar (bad magic)")),
    };
    let build = r.string()?;
    let (mut out, mut unknown) = (HashMap::new(), 0);
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let list = |r: &mut Reader| -> io::Result<Vec<u32>> { (0..r.u32()?).map(|_| r.u32()).collect() };
        let closed = list(&mut r)?;
        let busy = list(&mut r)?;
        let mut poses = Vec::new();
        for _ in 0..if v2 { r.u32()? } else { 0 } {
            let part = r.u32()?;
            let state = DoorState::from_u8(r.take(1)?[0]);
            let chain = read_chain(&mut r)?;
            match state {
                Some(state) => poses.push(DoorPose { part, state, chain }),
                None => unknown += 1,
            }
        }
        out.insert(id, DoorGroups { closed, busy, poses });
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the door groups"));
    }
    Ok((build, out, unknown))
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
        let (build, back, unknown) = decode(&encode("26139947", &doors))?;
        assert_eq!((build.as_str(), back, unknown), ("26139947", doors, 0));
        assert!(decode(b"RSFRSC01").is_err());
        let mut v1 = MAGIC_V1.to_vec();
        put_str(&mut v1, "26139947");
        [1, 7, 1, 0, 0].into_iter().for_each(|x| put_u32(&mut v1, x));
        let (_, old, _) = decode(&v1)?;
        assert_eq!(old[&7], DoorGroups { closed: vec![0], busy: Vec::new(), poses: Vec::new() });
        Ok(())
    }

    #[test]
    fn loaded_poses_go_to_their_own_sidecar_and_unknown_states_skip() -> io::Result<()> {
        let trs = Trs { position: v3(0.0, 1.0, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0) };
        let pose = |state| DoorPose { part: 1, state, chain: vec![trs] };
        let full = DoorGroups { closed: vec![0], busy: vec![2], poses: vec![pose(DoorState::Open), pose(DoorState::LoadedFirst)] };
        let doors = HashMap::from([(7, full), (9, DoorGroups::default())]);
        let (_, mut back, _) = decode(&encode("b", &doors))?;
        assert!(back.values().all(|g| g.poses.iter().all(|p| in_door_file(p.state))));
        let (_, loaded, _) = decode(&encode_loaded("b", &doors).ok_or_else(|| bad("no loaded poses"))?)?;
        assert_eq!(loaded.keys().collect::<Vec<_>>(), [&7]);
        merge_loaded(&mut back, loaded);
        assert_eq!(back, doors);
        assert!(encode_loaded("b", &HashMap::from([(9, DoorGroups::default())])).is_none());
        let mut future = encode("b", &HashMap::from([(7, DoorGroups { poses: vec![pose(DoorState::Open)], ..Default::default() })]));
        let state_at = future.len() - (4 + 40) - 1;
        future[state_at] = 9;
        let (_, skipped, unknown) = decode(&future)?;
        assert_eq!((skipped[&7].poses.len(), unknown), (0, 1));
        Ok(())
    }
}
