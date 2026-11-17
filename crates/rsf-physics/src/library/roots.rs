//! Prefab root scales: `Instantiate` keeps the prefab root's `localScale`, so a spawned or
//! restored entity's `lossyScale` starts there (placements carry their own). Only non-unit ones
//! are kept, in the `.root` sidecar (old readers ignore it; without it every root scale is one).

use std::collections::HashMap;
use std::io;

use super::codec::{Reader, bad, put_str, put_u32};
use super::components::{CLASS_GAMEOBJECT, CLASS_TRANSFORM, trs};
use super::walk::{Site, Sources};
use super::ColliderLibrary;
use crate::math::{Vec3, v3};

const MAGIC: &[u8; 8] = b"RSFRSC01";

impl Sources<'_> {
    /// The root Transform's `m_LocalScale` of the prefab GameObject at `root`.
    pub(super) fn root_scale(&self, root: Site) -> Option<Vec3> {
        let (CLASS_GAMEOBJECT, go) = self.read(root)? else { return None };
        go.get("m_Component")?.as_array()?.iter().find_map(|e| match e.get("component") {
            Some(rsf_assets::Value::Pptr(0, id)) => match self.read(root.with_path_id(*id))? {
                (CLASS_TRANSFORM, v) => Some(trs(&v).scale),
                _ => None,
            },
            _ => None,
        })
    }
}

impl ColliderLibrary {
    /// Prefab `id`'s root `localScale` (one when unknown).
    pub fn root_scale(&self, id: u32) -> Vec3 {
        self.root_scales.get(&id).copied().unwrap_or(v3(1.0, 1.0, 1.0))
    }

    pub fn roots_path(colliders: &std::path::Path) -> std::path::PathBuf {
        colliders.with_extension("root")
    }
}

pub(super) fn is_unit(s: Vec3) -> bool {
    s.x == 1.0 && s.y == 1.0 && s.z == 1.0
}

pub(super) fn encode(build: &str, scales: &HashMap<u32, Vec3>) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(MAGIC);
    put_str(&mut w, build);
    let mut ids: Vec<u32> = scales.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        let s = scales[&id];
        [id, s.x.to_bits(), s.y.to_bits(), s.z.to_bits()].into_iter().for_each(|v| put_u32(&mut w, v));
    }
    w
}

/// The sidecar's build and root scales.
pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, Vec3>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a root-scale sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let [x, y, z] = [r.u32()?, r.u32()?, r.u32()?].map(f32::from_bits);
        out.insert(id, v3(x, y, z));
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the root scales"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_round_trips() -> io::Result<()> {
        let scales = HashMap::from([(7, v3(1.495, 1.495, 1.495)), (3, v3(0.5, 2.0, 1.0))]);
        let (build, back) = decode(&encode("26139947", &scales))?;
        assert_eq!((build.as_str(), back), ("26139947", scales));
        assert!(decode(b"RSFTRG01").is_err());
        Ok(())
    }
}
