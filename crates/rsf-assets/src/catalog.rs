//! Prefab path -> root GameObject, across the whole install. Rust's prefabs live in three places:
//!
//! - AssetBundle containers key a few bundles' prefabs by project path (`items.preload` etc.);
//!   `content.bundle`'s container has none (only model/material/asset entries).
//! - The assembled prefabs are root GameObjects of the `AssetScene` scenes in
//!   `assetscenes.bundle`, named either by full project path or by file stem.
//! - Stem-named roots get their full path from `manifest.asset`'s pooled strings.

use crate::assetbundle;
use crate::manifest::{Manifest, short_name};
use crate::resolve::{Located, Resolver, SectionId};
use crate::serialized::{CLASS_ASSETBUNDLE, CLASS_TRANSFORM};
use crate::typed::{GameObject, Transform};
use memmap2::Mmap;
use std::collections::HashMap;
use std::io;

#[derive(Default)]
pub struct Catalog<'r> {
    /// Lowercase project path -> root GameObject, sorted by path.
    pub entries: Vec<(String, Located<'r>)>,
    /// Sections whose container or scene roots failed to read.
    pub skipped: Vec<String>,
    /// `content.bundle`'s `manifest.asset`: asset guids (GameObjectRef) and StringPool ids
    /// (network prefab ids) to project paths.
    pub manifest: Manifest,
}

impl<'r> Catalog<'r> {
    pub fn find(&self, path: &str) -> Option<Located<'r>> {
        let i = self
            .entries
            .binary_search_by(|(p, _)| p.as_str().cmp(path))
            .ok()?;
        Some(self.entries[i].1)
    }

    /// A GameObjectRef guid's prefab path (lowercase) when the catalog holds that prefab.
    pub fn guid_path(&self, guid: &str) -> Option<String> {
        self.manifest
            .path_of(guid)
            .filter(|p| self.find(p).is_some())
    }

    /// A network prefab id (StringPool hash of the path) to its prefab path (lowercase).
    pub fn pool_path(&self, id: u32) -> Option<String> {
        self.manifest.pool.get(&id).map(|p| p.to_ascii_lowercase())
    }
}

/// Whether a section is one of the prefab-holding scenes (not their `.sharedAssets` partner).
fn is_prefab_scene(name: &str) -> bool {
    name.contains("AssetScene") && !name.ends_with(".sharedAssets")
}

/// Index of everything [`Catalog`] can name. Parses every section once.
pub fn build<'r>(res: &'r Resolver<'_, Mmap>) -> Catalog<'r> {
    let mut found: HashMap<String, Located<'r>> = HashMap::new();
    let mut stems: HashMap<String, Located<'r>> = HashMap::new();
    let mut manifest = None;
    let mut skipped = Vec::new();
    for id in res.ids() {
        let name = res.name(id);
        let r = containers(res, id, &mut found, &mut manifest).and_then(|()| {
            if is_prefab_scene(name) {
                scene_roots(res, id, &mut found, &mut stems)
            } else {
                Ok(())
            }
        });
        if let Err(e) = r {
            skipped.push(format!("{name}: {e}"));
        }
    }
    let manifest = manifest.unwrap_or_default();
    for path in manifest.pool.values().map(|p| p.to_ascii_lowercase()) {
        if path.ends_with(".prefab")
            && !found.contains_key(&path)
            && let Some(at) = stems.get(&short_name(&path))
        {
            found.insert(path, *at);
        }
    }
    let mut entries: Vec<_> = found.into_iter().collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Catalog {
        entries,
        skipped,
        manifest,
    }
}

fn containers<'r>(
    res: &'r Resolver<'_, Mmap>,
    id: SectionId,
    found: &mut HashMap<String, Located<'r>>,
    manifest: &mut Option<Manifest>,
) -> io::Result<()> {
    let s = res.section(id)?;
    for ab in
        s.sf.objects
            .iter()
            .filter(|o| o.class_id == CLASS_ASSETBUNDLE)
    {
        for e in assetbundle::read(&s.data, ab)? {
            if e.path == "assets/manifest.asset" && manifest.is_none() {
                *manifest = Some(Manifest::read(res.bundle(id))?);
            }
            if !e.path.ends_with(".prefab") || found.contains_key(&e.path) {
                continue;
            }
            if let Some(object) = res.object(id, e.path_id)? {
                found.insert(
                    e.path,
                    Located {
                        section: id,
                        object,
                    },
                );
            }
        }
    }
    Ok(())
}

/// Root GameObjects (Transform without a parent) of a scene: full-path names into `found`,
/// stems into `stems`.
fn scene_roots<'r>(
    res: &'r Resolver<'_, Mmap>,
    id: SectionId,
    found: &mut HashMap<String, Located<'r>>,
    stems: &mut HashMap<String, Located<'r>>,
) -> io::Result<()> {
    let s = res.section(id)?;
    for t in
        s.sf.objects
            .iter()
            .filter(|o| o.class_id == CLASS_TRANSFORM)
    {
        let t: Transform = s.typed(t).map_err(io::Error::other)?;
        if !t.father.is_null() || t.game_object.file_id != 0 {
            continue;
        }
        let Some(object) = res.object(id, t.game_object.path_id)? else {
            continue;
        };
        let go: GameObject = s.typed(object).map_err(io::Error::other)?;
        let name = go.name.to_ascii_lowercase();
        let at = Located {
            section: id,
            object,
        };
        let map = if name.ends_with(".prefab") {
            &mut *found
        } else {
            &mut *stems
        };
        map.entry(name).or_insert(at);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_prefab_scene;

    #[test]
    fn prefab_scenes_exclude_shared_assets() {
        assert!(is_prefab_scene("BuildPlayer-AssetScene-monument.23"));
        assert!(!is_prefab_scene(
            "BuildPlayer-AssetScene-monument.23.sharedAssets"
        ));
        assert!(!is_prefab_scene("BuildPlayer-Procedural Map"));
        assert!(!is_prefab_scene("CAB-e2446ae3835fd7310524e3e713bd9b72"));
    }
}
