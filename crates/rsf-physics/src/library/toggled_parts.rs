//! Parts under GameObjects a server-side `EntityFlag_Toggle` switches (`.togl` sidecar, RSFTOG01): which library parts
//! sit under each, and the solids of the ones the prefab stores inactive, which `colliders5.bin` leaves out.
//! `rsf-physics toggles` bakes it onto an existing library (`toggle_bake`). Old readers ignore it.
//!
//! TODO(exact): solids switched by GameObject only; a toggle's `Collider.enabled` calls and triggers are not in it.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::codec::{Reader, bad, put_meshes, put_parts, put_str, put_u32, read_meshes, read_parts};
use super::codec_sections::{put_list, read_list};
use super::{ColliderLibrary, Part, PartShape};
use crate::mesh::TriMesh;

const MAGIC: &[u8; 8] = b"RSFTOG01";

#[derive(Clone, Debug, PartialEq)]
pub struct ToggledNode {
    /// The GameObject's path below the prefab's root, as truth names a toggle's target.
    pub path: String,
    /// `m_IsActive` in the prefab.
    pub active: bool,
    /// The library parts under it (none when inactive).
    pub parts: Vec<u32>,
    /// An inactive one's own solids.
    pub asleep: Vec<Part>,
}

/// The sidecar's content; `asleep` parts index `meshes` until a library adopts them.
#[derive(Clone, Default)]
pub struct ToggledParts {
    pub nodes: HashMap<u32, Vec<ToggledNode>>,
    pub meshes: Vec<Arc<TriMesh>>,
}

impl ToggledParts {
    fn rebase(&mut self, base: u32) {
        for part in self.nodes.values_mut().flatten().flat_map(|n| &mut n.asleep) {
            if let PartShape::Mesh { mesh, .. } = &mut part.shape {
                *mesh += base;
            }
        }
    }

    pub fn encode(&self, build: &str) -> Vec<u8> {
        let mut w = MAGIC.to_vec();
        put_str(&mut w, build);
        put_meshes(&mut w, &self.meshes);
        let mut ids: Vec<u32> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        put_u32(&mut w, ids.len() as u32);
        for id in ids {
            put_u32(&mut w, id);
            put_u32(&mut w, self.nodes[&id].len() as u32);
            for n in &self.nodes[&id] {
                put_str(&mut w, &n.path);
                put_u32(&mut w, u32::from(n.active));
                put_list(&mut w, &n.parts);
                put_parts(&mut w, &n.asleep);
            }
        }
        w
    }

    pub(super) fn decode(bytes: &[u8]) -> io::Result<(String, ToggledParts)> {
        let mut r = Reader { bytes, at: 0 };
        if r.take(8)? != MAGIC {
            return Err(bad("not a toggled-parts sidecar (bad magic)"));
        }
        let build = r.string()?;
        let meshes = read_meshes(&mut r)?;
        let mut nodes = HashMap::new();
        for _ in 0..r.u32()? {
            let id = r.u32()?;
            let list = (0..r.u32()?)
                .map(|_| Ok(ToggledNode { path: r.string()?, active: r.u32()? != 0, parts: read_list(&mut r)?, asleep: read_parts(&mut r, true, meshes.len())? }))
                .collect::<io::Result<Vec<_>>>()?;
            nodes.insert(id, list);
        }
        if r.at != r.bytes.len() {
            return Err(bad("trailing bytes after the toggled parts"));
        }
        Ok((build, ToggledParts { nodes, meshes }))
    }
}

impl ColliderLibrary {
    /// Prefab `id`'s solids with every toggled GameObject as `set` leaves it (`None`: as in the prefab); `None` for a
    /// prefab without toggled solids.
    pub fn toggled(&self, id: u32, set: impl Fn(&str) -> Option<bool>) -> Option<Vec<Part>> {
        let nodes = self.toggled.get(&id)?;
        let on: Vec<bool> = nodes.iter().map(|n| set(&n.path).unwrap_or(n.active)).collect();
        let off = |i: usize| nodes.iter().zip(&on).any(|(n, &on)| !on && n.parts.contains(&(i as u32)));
        let own = self.prefab(id).unwrap_or_default().iter().enumerate().filter(|(i, _)| !off(*i)).map(|(_, p)| p);
        let woken = nodes.iter().zip(&on).filter(|(_, on)| **on).flat_map(|(n, _)| &n.asleep);
        Some(own.chain(woken).cloned().collect())
    }

    pub fn toggled_nodes(&self, id: u32) -> &[ToggledNode] {
        self.toggled.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn toggled_path(colliders: &Path) -> PathBuf {
        colliders.with_extension("togl")
    }

    /// Takes the sidecar's parts, its meshes after every other.
    pub fn adopt_toggled(&mut self, mut toggled: ToggledParts) {
        let base = self.meshes.len();
        toggled.rebase(base as u32);
        self.toggled_base = Some(base);
        self.meshes.append(&mut toggled.meshes);
        self.toggled = toggled.nodes;
    }

    pub(super) fn read_toggled(&mut self, path: &Path) -> io::Result<()> {
        let Ok(bytes) = std::fs::read(Self::toggled_path(path)) else { return Ok(()) };
        let (build, toggled) = ToggledParts::decode(&bytes)?;
        if build != self.build {
            return Err(bad(&format!("toggled-parts sidecar is build {build}, colliders {}", self.build)));
        }
        self.adopt_toggled(toggled);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    fn part(x: f32) -> Part {
        Part { layer: 16, exclude_layers: 0, chain: Vec::new(), shape: PartShape::Box { center: v3(x, 0.0, 0.0), size: v3(1.0, 1.0, 1.0) } }
    }

    fn library() -> ColliderLibrary {
        let node = |path: &str, active, parts, asleep| ToggledNode { path: path.into(), active, parts, asleep };
        let nodes = HashMap::from([(7, vec![node("Open", false, vec![], vec![part(5.0)]), node("Closed", true, vec![1], vec![])])]);
        let mut lib = ColliderLibrary::new("b".into(), HashMap::from([(7, vec![part(0.0), part(1.0)])]), Vec::new());
        lib.adopt_toggled(ToggledParts { nodes, meshes: Vec::new() });
        lib
    }

    #[test]
    fn a_toggle_swaps_the_closed_parts_for_the_open_ones() {
        let lib = library();
        let open = lib.toggled(7, |p| Some(p == "Open"));
        assert_eq!(open, Some(vec![part(0.0), part(5.0)]));
        assert_eq!(lib.toggled(7, |_| None), Some(vec![part(0.0), part(1.0)]));
        assert_eq!(lib.toggled(8, |_| None), None);
    }

    #[test]
    fn the_sidecar_round_trips() -> io::Result<()> {
        let lib = library();
        let (build, back) = ToggledParts::decode(&ToggledParts { nodes: lib.toggled.clone(), meshes: Vec::new() }.encode("b"))?;
        assert_eq!((build.as_str(), back.nodes), ("b", lib.toggled));
        Ok(())
    }
}
