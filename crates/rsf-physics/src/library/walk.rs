//! Reading prefab hierarchies out of the install's bundles: the GameObject index, object reads and
//! mesh decoding (the walk itself: `walk_prefab`). Built on rustmap-assets' bundle,
//! serialized-file and type-tree readers; the join rules follow its `corpus.rs`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use rustmap_assets::cache::{self, Section};
use rustmap_assets::object::{self, AssetRef, Value};

use super::components::CLASS_GAMEOBJECT;
use super::{PartShape, Trs};
use crate::math::{Vec3, v3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Site {
    source: usize,
    section: usize,
    path_id: i64,
}

impl Site {
    pub(super) fn with_path_id(self, path_id: i64) -> Site {
        Site { path_id, ..self }
    }

    pub(super) fn path_id(self) -> i64 {
        self.path_id
    }
}

struct Source {
    file: File,
    sections: Vec<Section>,
    payload: Option<u64>,
    indices: Vec<BTreeMap<i64, usize>>,
}

pub(super) struct Sources {
    list: Vec<Source>,
    by_cab: HashMap<String, (usize, usize)>,
}

/// A collider found by the walk; meshes still name their asset rather than a library index.
pub(super) struct RawPart {
    pub layer: u8,
    pub exclude_layers: i32,
    pub chain: Vec<Trs>,
    pub shape: PartShape,
    pub mesh: Option<Site>,
    pub kind: RawKind,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum RawKind {
    Solid,
    /// A `TerrainCollisionTrigger` volume.
    TerrainIgnore,
    /// A Prevent_Building collider (a trigger, or a copy of a solid); its `PreventBuildingMonumentTag`'s monument display name
    /// ("" without a tag or an attached monument).
    PreventBuilding(String),
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Skipped {
    pub inactive_objects: usize,
    pub disabled: usize,
    pub triggers: usize,
    pub null_meshes: usize,
    pub realmed: usize,
    /// Colliders on "Server Cull" GameObjects.
    pub server_cull: usize,
}

impl Sources {
    pub(super) fn open(bundles: &[PathBuf], cache_dir: &Path) -> io::Result<Sources> {
        std::fs::create_dir_all(cache_dir)?;
        let mut list = Vec::new();
        for path in bundles {
            let (file, sections, payload) = cache::open_all(path, cache_dir)?;
            let indices = sections
                .iter()
                .map(|s| rustmap_assets::prefab::index(&s.sf))
                .collect();
            list.push(Source {
                file,
                sections,
                payload,
                indices,
            });
        }
        let mut by_cab = HashMap::new();
        for (si, source) in list.iter().enumerate() {
            for (ci, section) in source.sections.iter().enumerate() {
                by_cab.entry(section.name.clone()).or_insert((si, ci));
            }
        }
        Ok(Sources { list, by_cab })
    }

    /// Every GameObject whose lowercased name is in `wanted`.
    pub(super) fn index_names(&mut self, wanted: &HashSet<String>) -> HashMap<String, Vec<Site>> {
        let mut out: HashMap<String, Vec<Site>> = HashMap::new();
        for (si, source) in self.list.iter_mut().enumerate() {
            for (ci, section) in source.sections.iter().enumerate() {
                let sf = &section.sf;
                for o in sf.objects.iter().filter(|o| o.class_id == CLASS_GAMEOBJECT) {
                    let Ok(v) =
                        object::read(&mut source.file, sf.nodes(o), o.start, o.size, sf.base)
                    else {
                        continue;
                    };
                    let Some(name) = v.get("m_Name").and_then(Value::as_str) else {
                        continue;
                    };
                    let lower = name.to_lowercase();
                    if wanted.contains(&lower) {
                        out.entry(lower).or_default().push(Site {
                            source: si,
                            section: ci,
                            path_id: o.path_id,
                        });
                    }
                }
            }
        }
        out
    }

    pub(super) fn read(&mut self, site: Site) -> Option<(i32, Value)> {
        let source = self.list.get_mut(site.source)?;
        let &i = source.indices.get(site.section)?.get(&site.path_id)?;
        let sf = &source.sections[site.section].sf;
        let o = &sf.objects[i];
        let v = object::read(&mut source.file, sf.nodes(o), o.start, o.size, sf.base).ok()?;
        Some((o.class_id, v))
    }

    /// Where a reference made from `site` points: `file_id` 0 is the same section, otherwise an
    /// external named by CAB id or (assetscenes) by section name.
    pub(super) fn locate(&self, site: Site, r: AssetRef) -> Option<Site> {
        if r.file_id == 0 {
            return Some(Site {
                path_id: r.path_id,
                ..site
            });
        }
        let sf = &self.list[site.source].sections[site.section].sf;
        let external = sf.externals.get(r.file_id as usize - 1)?;
        if external.starts_with("Library/") || external.starts_with("Resources/") {
            return None;
        }
        let (source, section) = *self.by_cab.get(external.rsplit('/').next()?)?;
        Some(Site {
            source,
            section,
            path_id: r.path_id,
        })
    }

    /// The mesh's positions and every submesh's triangles, rebased.
    pub(super) fn mesh(&mut self, site: Site) -> io::Result<(Vec<Vec3>, Vec<u32>)> {
        let (_, v) = self.read(site).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "no mesh object at that site")
        })?;
        let source = &mut self.list[site.source];
        let skew = source.sections[site.section].sf.skew;
        let data = rustmap_assets::mesh::vertex_bytes(&mut source.file, &v, source.payload, skew)?;
        let mesh = rustmap_assets::mesh::parse(&v, &data)?;
        let positions = mesh
            .positions
            .iter()
            .map(|p| v3(p[0], p[1], p[2]))
            .collect();
        let indices = mesh
            .submeshes
            .iter()
            .flat_map(|s| mesh.triangles(s))
            .collect();
        Ok((positions, indices))
    }
}
