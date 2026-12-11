//! Part paths (`.ppth` sidecar, RSFPTH01): each part's GameObject path from the root's child down,
//! `/`-joined names (the root itself: ""), the form of truth `fieldposes.json`'s `path`, so a
//! reader can key a part on the field that references it (`VineSwingingTree.StumpCollider`).
//! Old readers ignore the file; without it no part has a path.

use std::collections::HashMap;
use std::io;

use super::ColliderLibrary;
use super::codec::{Reader, bad, put_str, put_u32};
use super::walk::Level;

const MAGIC: &[u8; 8] = b"RSFPTH01";

impl ColliderLibrary {
    /// Prefab `id`'s part `i`'s GameObject path; `None` without the sidecar.
    pub fn part_path(&self, id: u32, i: usize) -> Option<&str> {
        self.paths.get(&id)?.get(i).map(String::as_str)
    }

    pub fn paths_path(colliders: &std::path::Path) -> std::path::PathBuf {
        colliders.with_extension("ppth")
    }
}

pub(super) fn path(levels: &[Level]) -> String {
    levels.iter().map(|l| l.0.as_str()).collect::<Vec<_>>().join("/")
}

pub(super) fn encode(build: &str, paths: &HashMap<u32, Vec<String>>) -> Vec<u8> {
    let mut w = MAGIC.to_vec();
    put_str(&mut w, build);
    let mut ids: Vec<u32> = paths.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        put_u32(&mut w, id);
        put_u32(&mut w, paths[&id].len() as u32);
        for p in &paths[&id] {
            put_str(&mut w, p);
        }
    }
    w
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, Vec<String>>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a part-path sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let paths = (0..r.u32()?).map(|_| r.string()).collect::<io::Result<Vec<_>>>()?;
        out.insert(id, paths);
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the part paths"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_round_trip() -> io::Result<()> {
        let levels: Vec<Level> = vec![("dismountPoints".into(), 0, 1), ("Dismount (1)".into(), 0, 1)];
        let paths = HashMap::from([(7, vec![String::new(), path(&levels)])]);
        let (build, back) = decode(&encode("b1", &paths))?;
        assert_eq!((build.as_str(), back), ("b1", paths));
        Ok(())
    }
}
