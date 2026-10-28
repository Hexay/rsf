//! Reading prefab hierarchies out of the install's bundles: the GameObject index, the walk from a
//! prefab root to its colliders, and mesh decoding. Built on rustmap-assets' bundle, serialized-file
//! and type-tree readers; the join rules follow its `corpus.rs`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use rustmap_assets::cache::{self, Section};
use rustmap_assets::object::{self, AssetRef, Value};

use super::components::{
    CLASS_BOX_COLLIDER, CLASS_CAPSULE_COLLIDER, CLASS_GAMEOBJECT, CLASS_MESH_COLLIDER,
    CLASS_MONOBEHAVIOUR, CLASS_RECT_TRANSFORM, CLASS_SPHERE_COLLIDER, CLASS_TRANSFORM, primitive,
    trs,
};
use super::{PartShape, Trs};
use crate::math::{Vec3, v3};
/// A cycle guard for malformed hierarchies, not a filter (rustmap-assets corpus.rs uses 24).
const MAX_DEPTH: usize = 24;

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
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Skipped {
    pub inactive_objects: usize,
    pub disabled: usize,
    pub triggers: usize,
    pub null_meshes: usize,
    pub realmed: usize,
}

/// port: RealmedCollider.PreProcess (serverside, `tree.simplified_collider` false — the default):
/// the `ServerCollider` is removed and the `ClientCollider` kept. Trees carry one: a simplified
/// capsule fatter than the trunk mesh, which would block hits on the bark.
fn realmed_server_collider(v: &Value) -> Option<i64> {
    let id = |k: &str| match v.get(k) {
        Some(Value::Pptr(0, id)) => Some(*id),
        _ => None,
    };
    let server = id("ServerCollider").filter(|&s| s != 0)?;
    (id("ClientCollider")? != server).then_some(server)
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

    /// Every enabled, non-trigger collider under the GameObject at `root`, skipping inactive subtrees.
    pub(super) fn walk(&mut self, root: Site, skipped: &mut Skipped) -> Vec<RawPart> {
        let mut out = Vec::new();
        let mut removed = HashSet::new();
        let mut stack = vec![(root.path_id, Vec::<Trs>::new(), 0usize)];
        let mut seen = HashSet::new();
        while let Some((id, chain, depth)) = stack.pop() {
            if depth > MAX_DEPTH || !seen.insert(id) {
                continue;
            }
            let go_site = Site {
                path_id: id,
                ..root
            };
            let Some((CLASS_GAMEOBJECT, go)) = self.read(go_site) else {
                continue;
            };
            // Prefab roots are stored deactivated in the scene bundles; spawning activates them.
            if depth > 0 && go.get("m_IsActive").and_then(Value::as_i64).unwrap_or(1) == 0 {
                skipped.inactive_objects += 1;
                continue;
            }
            let layer = go.get("m_Layer").and_then(Value::as_i64).unwrap_or(0) as u8;
            let components: Vec<i64> = go
                .get("m_Component")
                .and_then(Value::as_array)
                .unwrap_or(&[])
                .iter()
                .filter_map(|e| match e.get("component") {
                    Some(Value::Pptr(0, id)) => Some(*id),
                    _ => None,
                })
                .collect();
            let mut own_chain = chain;
            let mut colliders = Vec::new();
            let mut children = Vec::new();
            for comp in components {
                let Some((class, v)) = self.read(Site {
                    path_id: comp,
                    ..root
                }) else {
                    continue;
                };
                match class {
                    CLASS_TRANSFORM | CLASS_RECT_TRANSFORM => {
                        if depth > 0 {
                            own_chain.push(trs(&v));
                        }
                        for child in v.get("m_Children").and_then(Value::as_array).unwrap_or(&[]) {
                            let Value::Pptr(0, t) = child else { continue };
                            if let Some((_, tv)) = self.read(Site {
                                path_id: *t,
                                ..root
                            }) && let Some(Value::Pptr(0, child_go)) = tv.get("m_GameObject")
                            {
                                children.push(*child_go);
                            }
                        }
                    }
                    CLASS_BOX_COLLIDER
                    | CLASS_SPHERE_COLLIDER
                    | CLASS_CAPSULE_COLLIDER
                    | CLASS_MESH_COLLIDER => colliders.push((comp, class, v)),
                    CLASS_MONOBEHAVIOUR => removed.extend(realmed_server_collider(&v)),
                    _ => {}
                }
            }
            stack.extend(
                children
                    .into_iter()
                    .map(|c| (c, own_chain.clone(), depth + 1)),
            );
            for (comp, class, v) in colliders {
                if v.get("m_Enabled").and_then(Value::as_i64).unwrap_or(1) == 0 {
                    skipped.disabled += 1;
                    continue;
                }
                if v.get("m_IsTrigger").and_then(Value::as_i64).unwrap_or(0) != 0 {
                    skipped.triggers += 1;
                    continue;
                }
                let (shape, mesh) = match primitive(class, &v) {
                    Some(shape) => (shape, None),
                    None => {
                        let Some(site) = v
                            .get("m_Mesh")
                            .and_then(Value::as_asset_ref)
                            .and_then(|r| self.locate(go_site, r))
                        else {
                            skipped.null_meshes += 1;
                            continue;
                        };
                        let convex = v.get("m_Convex").and_then(Value::as_i64).unwrap_or(0) != 0;
                        (PartShape::Mesh { mesh: 0, convex }, Some(site))
                    }
                };
                let exclude_layers = v
                    .get("m_ExcludeLayers")
                    .and_then(|b| b.get("m_Bits"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32;
                out.push((
                    comp,
                    RawPart {
                        layer,
                        exclude_layers,
                        chain: own_chain.clone(),
                        shape,
                        mesh,
                    },
                ));
            }
        }
        let before = out.len();
        out.retain(|(comp, _)| !removed.contains(comp));
        skipped.realmed += before - out.len();
        out.into_iter().map(|(_, part)| part).collect()
    }
}
