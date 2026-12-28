//! The trigger side lists beside the solid parts: Prevent_Building colliders (monument no-build
//! volumes; every query but `DeployVolume`'s, `QueryTriggerInteraction.Collide`, ignores
//! triggers) and `TerrainCollisionTrigger` volumes. The former's `ColliderInfo.flags` live in the
//! `.cinf` sidecar.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use super::codec::{Reader, bad, put_str, put_u32};
use super::{ColliderLibrary, Part, Trs, place};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};
use crate::shape::Collider;

const MAGIC: &[u8; 8] = b"RSFCNF01";

/// What `DeployVolume.CheckFlags` reads beside a Prevent_Building collider.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreventTag {
    /// `PreventBuildingMonumentTag`'s monument display name ("" for none).
    pub monument: String,
    /// `ColliderInfo.flags` (0 without the component: no flag test then passes, as in vanilla).
    pub flags: i32,
}

impl ColliderLibrary {
    /// Prefab `id`'s `TerrainCollisionTrigger` volumes at a placement, as `instantiate` places
    /// colliders (owner 0).
    pub fn instantiate_ignores(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3, out: &mut Vec<Collider>) {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        for part in self.ignores.get(&id).into_iter().flatten() {
            if let Some(geom) = place::place(&self.meshes, part, &root, None, place::Form::Static) {
                out.push(Collider { geom, layer: part.layer, owner: 0, px: None });
            }
        }
    }

    /// Prefab `id`'s terrain-ignore volumes.
    pub fn ignores(&self, id: u32) -> &[Part] {
        self.ignores.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn ignore_count(&self) -> usize {
        self.ignores.values().map(Vec::len).sum()
    }

    /// Prefab `id`'s Prevent_Building colliders at a placement (owner 0), each with its tag, as
    /// `instantiate` places colliders.
    pub fn instantiate_prevent(
        &self,
        id: u32,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        out: &mut Vec<(Collider, PreventTag)>,
    ) {
        let root = Trs {
            position,
            rotation: normalize_on_store(rotation),
            scale,
        };
        let flags = self.prevent_flags.get(&id).map_or(&[][..], Vec::as_slice);
        for (i, (part, monument)) in self.prevent(id).iter().enumerate() {
            if let Some(geom) = place::place(&self.meshes, part, &root, None, place::Form::Static) {
                let tag = PreventTag { monument: monument.clone(), flags: flags.get(i).copied().unwrap_or(0) };
                out.push((Collider { geom, layer: part.layer, owner: 0, px: None }, tag));
            }
        }
    }

    /// Prefab `id`'s Prevent_Building colliders.
    pub fn prevent(&self, id: u32) -> &[(Part, String)] {
        self.prevent.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn set_prevent(&mut self, id: u32, parts: Vec<(Part, String)>) {
        self.prevent.insert(id, parts);
    }

    /// Prefab `id`'s `ColliderInfo.flags`, one per `prevent` part (fixtures).
    pub fn set_prevent_flags(&mut self, id: u32, flags: Vec<i32>) {
        self.prevent_flags.insert(id, flags);
    }

    pub fn prevent_count(&self) -> usize {
        self.prevent.values().map(Vec::len).sum()
    }

    /// The `ColliderInfo` sidecar beside a `colliders5.bin` (without it every flag is 0).
    pub fn prevent_flags_path(colliders: &Path) -> PathBuf {
        colliders.with_extension("cinf")
    }
}

pub(super) fn encode(build: &str, flags: &HashMap<u32, Vec<i32>>) -> Vec<u8> {
    let mut w = MAGIC.to_vec();
    put_str(&mut w, build);
    let mut ids: Vec<u32> = flags.keys().copied().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        put_u32(&mut w, id);
        put_u32(&mut w, flags[&id].len() as u32);
        flags[&id].iter().for_each(|&f| put_u32(&mut w, f as u32));
    }
    w
}

/// The sidecar's build and flags.
pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, HashMap<u32, Vec<i32>>)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a ColliderInfo sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut out = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        let n = r.u32()?;
        out.insert(id, (0..n).map(|_| Ok(r.u32()? as i32)).collect::<io::Result<Vec<_>>>()?);
    }
    if r.at != r.bytes.len() {
        return Err(bad("trailing bytes after the ColliderInfo flags"));
    }
    Ok((build, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_round_trips() -> io::Result<()> {
        let flags = HashMap::from([(7, vec![0, 0x200, 0x20]), (3, vec![-1])]);
        let (build, back) = decode(&encode("26139947", &flags))?;
        assert_eq!((build.as_str(), back), ("26139947", flags));
        assert!(decode(b"RSFRSC01").is_err());
        Ok(())
    }
}
