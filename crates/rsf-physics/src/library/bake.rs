//! Baking a `ColliderLibrary` for the prefabs a map places, from a game install's bundles.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use rsf_assets::Library;

use super::actors::NO_MATERIAL;
use super::scene::intern;
use super::walk::{RawKind, RawPart, Site, Skipped, Sources};
use super::destroy::Destroyer;
use super::triggers::TriggerBake;
use super::{ColliderLibrary, NO_MESH, Part, PartShape};
use crate::mesh::TriMesh;

pub struct BakeInput {
    pub build: String,
    /// Opened in this order; a name found in several keeps the walk with the most colliders.
    pub bundles: Vec<PathBuf>,
    /// Prefab id → asset path (`read_stringpool`).
    pub paths: HashMap<u32, String>,
    pub ids: Vec<u32>,
    /// `ServerGib` prefabs baked as their gib source's pieces instead (`walk_gibs`).
    pub gib_sources: HashSet<u32>,
}

#[derive(Default, Debug, Clone)]
pub struct BakeReport {
    pub wanted: usize,
    pub unnamed: usize,
    pub not_found: usize,
    pub without_colliders: usize,
    pub with_colliders: usize,
    pub parts: [usize; 4],
    pub meshes: usize,
    pub triangles: usize,
    pub broken_meshes: usize,
    /// Prefabs with destruction-stage collider meshes.
    pub staged: usize,
    /// `TerrainCollisionTrigger` volumes.
    pub terrain_ignores: usize,
    /// Prevent_Building colliders (triggers too), and those naming their monument.
    pub prevent_building: usize,
    pub prevent_named: usize,
    /// `RandomDestroy`/`DestroyIfInMonumentNoBuildZone` components holding colliders.
    pub destroyers: usize,
    /// Distinct PhysicMaterials, and material references that did not resolve (default kept).
    pub materials: usize,
    pub unresolved_materials: usize,
    /// Solid parts under a map-nested `BaseEntity` GameObject (`ColliderLibrary::reroot_level`).
    pub rerooted: usize,
    /// Trigger colliders (the `.trig` sidecar).
    pub triggers: usize,
    pub skipped: Skipped,
    /// Per gib source prefab, its pieces' renderer names (part order), or why it was left out.
    pub gibs: Vec<(u32, Result<Vec<String>, String>)>,
    /// Layer → part count.
    pub layers: [usize; 32],
}

pub fn bake(input: &BakeInput) -> io::Result<(ColliderLibrary, BakeReport)> {
    let mut report = BakeReport::default();
    let mut ids: Vec<u32> = input.ids.clone();
    ids.sort_unstable();
    ids.dedup();
    report.wanted = ids.len();

    let keys: Vec<(u32, String, String)> = ids
        .iter()
        .filter_map(|id| {
            input
                .paths
                .get(id)
                .map(|p| (*id, p.to_lowercase(), stem(p)))
        })
        .collect();
    report.unnamed = ids.len() - keys.len();
    let wanted: HashSet<String> = keys
        .iter()
        .flat_map(|(_, full, stem)| [full.clone(), stem.clone()])
        .collect();

    let lib = Library::open_files(&input.bundles)?;
    let sources = Sources::parse_all(&lib);
    let by_name = sources.index_names(&wanted);

    let mut prefabs = HashMap::new();
    let mut stages = HashMap::new();
    let mut ignores = HashMap::new();
    let mut prevent = HashMap::new();
    let mut destroy = HashMap::new();
    let mut mesh_index: HashMap<Site, Option<u32>> = HashMap::new();
    let mut meshes = Vec::new();
    let mut material_index: HashMap<Site, u16> = HashMap::new();
    let mut materials = Vec::new();
    let mut part_materials = HashMap::new();
    let (mut reroots, mut root_scales) = (HashMap::new(), HashMap::new());
    let mut triggers = TriggerBake::default();
    for (id, full, stem) in &keys {
        // The full path is unambiguous; a stem can name several prefabs in different folders.
        let Some(sites) = by_name.get(full).or_else(|| by_name.get(stem)) else {
            report.not_found += 1;
            continue;
        };
        let mut best: Vec<RawPart> = Vec::new();
        let mut best_destroyers = Vec::new();
        let mut best_site = sites[0];
        let solid = |parts: &[RawPart]| parts.iter().filter(|p| p.kind == RawKind::Solid).count();
        // Triggers never decide the site (the solid lists stay as before triggers were baked).
        let kept = |parts: &[RawPart]| parts.iter().any(|p| p.kind != RawKind::Trigger);
        if input.gib_sources.contains(id) {
            let found = sites.iter().find_map(|&s| sources.walk_gib_source(s).map(|g| (s, g)));
            let Some((site, (raw, names))) = found else {
                report.gibs.push((*id, Err("no ServerGib _gibSource".into())));
                continue;
            };
            if raw.iter().any(|p| p.mesh.is_none()) {
                report.gibs.push((*id, Err(format!("a piece without a mesh: {names:?}"))));
                continue;
            }
            best = raw;
            best_site = site;
            report.gibs.push((*id, Ok(names)));
        }
        for &site in sites.iter().filter(|_| !input.gib_sources.contains(id)) {
            let (found, destroyers) = sources.walk(site, &mut report.skipped);
            if solid(&found) > solid(&best) || (!kept(&best) && kept(&found)) || (best.is_empty() && !found.is_empty()) {
                best = found;
                best_destroyers = destroyers;
                best_site = site;
            }
        }
        let mut destroyers: Vec<Destroyer> = best_destroyers
            .into_iter()
            .map(|(kind, chain)| Destroyer { kind, chain, solids: Vec::new(), ignores: Vec::new(), prevent: Vec::new() })
            .collect();
        let mut note = |raw: &[u16], pick: fn(&mut Destroyer) -> &mut Vec<u32>, index: usize| {
            raw.iter().for_each(|&d| pick(&mut destroyers[usize::from(d)]).push(index as u32));
        };
        let mut cache = MeshCache { index: &mut mesh_index, meshes: &mut meshes };
        if let Some(s) = sources.root_scale(best_site).filter(|&s| !super::roots::is_unit(s)) {
            root_scales.insert(*id, s);
        }
        let staged: Vec<Vec<u32>> = sources
            .stage_meshes(best_site)
            .into_iter()
            .map(|s| s.into_iter().map(|m| m.and_then(|m| cache.get(&sources,m)).unwrap_or(NO_MESH)).collect())
            .collect();
        if !staged.is_empty() {
            stages.insert(*id, staged);
        }
        let mut parts = Vec::with_capacity(best.len());
        let mut part_mats = Vec::with_capacity(best.len());
        let mut part_reroots = Vec::with_capacity(best.len());
        let mut volumes = Vec::new();
        let pieces = best.len();
        for raw in best {
            if raw.kind == RawKind::Trigger {
                triggers.add(&sources, raw);
                continue;
            }
            let shape = match (raw.shape, raw.mesh) {
                (PartShape::Mesh { convex, .. }, Some(site)) => {
                    let Some(mesh) = cache.get(&sources,site) else {
                        report.broken_meshes += 1;
                        continue;
                    };
                    PartShape::Mesh { mesh, convex }
                }
                (shape, _) => shape,
            };
            match raw.kind {
                RawKind::TerrainIgnore => {
                    report.terrain_ignores += 1;
                    note(&raw.destroyers, |d| &mut d.ignores, volumes.len());
                    volumes.push(Part { layer: raw.layer, exclude_layers: 0, chain: raw.chain, shape });
                    continue;
                }
                RawKind::PreventBuilding(monument) => {
                    report.prevent_building += 1;
                    report.prevent_named += usize::from(!monument.is_empty());
                    let part = Part { layer: raw.layer, exclude_layers: 0, chain: raw.chain, shape };
                    let list = prevent.entry(*id).or_insert_with(Vec::new);
                    note(&raw.destroyers, |d| &mut d.prevent, list.len());
                    list.push((part, monument));
                    continue;
                }
                RawKind::Solid | RawKind::Trigger => {}
            }
            let kind = match shape {
                PartShape::Box { .. } => 0,
                PartShape::Sphere { .. } => 1,
                PartShape::Capsule { .. } => 2,
                PartShape::Mesh { .. } => 3,
            };
            report.parts[kind] += 1;
            report.layers[(raw.layer & 31) as usize] += 1;
            let material = raw.material.map_or(NO_MATERIAL, |site| {
                *material_index.entry(site).or_insert_with(|| {
                    let m = sources.material(site);
                    report.unresolved_materials += usize::from(m.is_none());
                    m.map_or(NO_MATERIAL, |m| intern(&mut materials, m))
                })
            });
            part_mats.push(material);
            part_reroots.push(raw.entity);
            note(&raw.destroyers, |d| &mut d.solids, parts.len());
            parts.push(Part {
                layer: raw.layer,
                exclude_layers: raw.exclude_layers,
                chain: raw.chain,
                shape,
            });
        }
        triggers.finish(*id, &destroyers);
        // a gib's part index is its piece's: an undecodable mesh would shift the rest
        if input.gib_sources.contains(id) && parts.len() != pieces {
            if let Some(last) = report.gibs.last_mut() {
                last.1 = Err("an undecodable piece mesh".into());
            }
            continue;
        }
        if !volumes.is_empty() {
            ignores.insert(*id, volumes);
        }
        destroyers.retain(|d| !(d.solids.is_empty() && d.ignores.is_empty() && d.prevent.is_empty()));
        if !destroyers.is_empty() {
            report.destroyers += destroyers.len();
            destroy.insert(*id, destroyers);
        }
        if part_mats.iter().any(|&m| m != NO_MATERIAL) {
            part_materials.insert(*id, part_mats);
        }
        if part_reroots.iter().any(|&l| l != 0) {
            report.rerooted += part_reroots.iter().filter(|&&l| l != 0).count();
            reroots.insert(*id, part_reroots);
        }
        if parts.is_empty() {
            report.without_colliders += 1;
        } else {
            report.with_colliders += 1;
            prefabs.insert(*id, parts);
        }
    }
    report.meshes = meshes.len();
    report.triangles = meshes.iter().map(|m: &Arc<TriMesh>| m.triangle_count()).sum();
    report.staged = stages.len();
    let mut lib = ColliderLibrary::new(input.build.clone(), prefabs, meshes);
    lib.stages = stages;
    lib.ignores = ignores;
    lib.prevent = prevent;
    lib.destroyers = destroy;
    report.materials = materials.len();
    lib.materials = materials;
    lib.part_materials = part_materials;
    lib.reroots = reroots;
    lib.root_scales = root_scales;
    report.triggers = triggers.count();
    report.broken_meshes += triggers.broken_meshes;
    lib.triggers = triggers.set;
    Ok((lib, report))
}

/// Mesh assets decoded once each, by site; a broken mesh is remembered as `None`.
pub(super) struct MeshCache<'a> {
    pub index: &'a mut HashMap<Site, Option<u32>>,
    pub meshes: &'a mut Vec<Arc<TriMesh>>,
}

impl MeshCache<'_> {
    pub fn get(&mut self, sources: &Sources<'_>, site: Site) -> Option<u32> {
        if let Some(&i) = self.index.get(&site) {
            return i;
        }
        let mesh = sources
            .mesh(site)
            .ok()
            .and_then(|(v, i)| TriMesh::new(v, &i));
        let i = mesh.map(|m| {
            self.meshes.push(Arc::new(m));
            (self.meshes.len() - 1) as u32
        });
        self.index.insert(site, i);
        i
    }
}

/// `assets/.../rock_formation_small_a.prefab` -> `rock_formation_small_a`, lowercased because
/// scene object names do not always match the path's capitalisation.
fn stem(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .trim_end_matches(".prefab")
        .to_lowercase()
}
