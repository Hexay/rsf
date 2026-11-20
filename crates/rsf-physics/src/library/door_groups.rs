//! Door collider groups (`Door.ClosedColliderRoots` / `BusyColliderRoots`): which of a prefab's
//! parts sit under a closed root (active only while neither Open nor Busy) and under a busy root
//! (only while Busy). The `.door` sidecar only adds these indices: the parts stay in `prefabs` as
//! the prefab has them, old readers ignore it, and without it no prefab has groups.

use std::collections::{HashMap, HashSet};
use std::io;

use rsf_assets::Value;

use super::ColliderLibrary;
use super::codec::{Reader, bad, put_str, put_u32};

const MAGIC: &[u8; 8] = b"RSFDOR01";

/// Indices into the prefab's parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DoorGroups {
    pub closed: Vec<u32>,
    pub busy: Vec<u32>,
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
    /// Prefab `id`'s door collider groups, when it has any.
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
    }
    w
}

/// The sidecar's build and groups.
pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, DoorGroups>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a door-group sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let mut list = || -> io::Result<Vec<u32>> { (0..r.u32()?).map(|_| r.u32()).collect() };
        let closed = list()?;
        let busy = list()?;
        out.insert(id, DoorGroups { closed, busy });
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the door groups"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_round_trips() -> io::Result<()> {
        let doors = HashMap::from([(7, DoorGroups { closed: vec![0, 2], busy: vec![3, 4, 5] }), (9, DoorGroups::default())]);
        let (build, back) = decode(&encode("26139947", &doors))?;
        assert_eq!((build.as_str(), back), ("26139947", doors));
        assert!(decode(b"RSFRSC01").is_err());
        Ok(())
    }
}
