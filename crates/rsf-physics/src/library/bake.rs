//! Baking a `ColliderLibrary` for the prefabs a map places, from a game install's bundles.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use super::walk::{RawPart, Site, Skipped, Sources};
use super::{ColliderLibrary, Part, PartShape};
use crate::mesh::TriMesh;

pub struct BakeInput {
    pub build: String,
    /// Opened in this order; a name found in several keeps the walk with the most colliders.
    pub bundles: Vec<PathBuf>,
    /// Where bundles unpack to (gigabytes, once per bundle path).
    pub cache_dir: PathBuf,
    /// Prefab id → asset path (`read_stringpool`).
    pub paths: HashMap<u32, String>,
    pub ids: Vec<u32>,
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
    pub skipped: Skipped,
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
                .map(|p| (*id, p.to_lowercase(), rustmap_assets::corpus::stem(p)))
        })
        .collect();
    report.unnamed = ids.len() - keys.len();
    let wanted: HashSet<String> = keys
        .iter()
        .flat_map(|(_, full, stem)| [full.clone(), stem.clone()])
        .collect();

    let mut sources = Sources::open(&input.bundles, &input.cache_dir)?;
    let by_name = sources.index_names(&wanted);

    let mut prefabs = HashMap::new();
    let mut mesh_index: HashMap<Site, Option<u32>> = HashMap::new();
    let mut meshes = Vec::new();
    for (id, full, stem) in &keys {
        // The full path is unambiguous; a stem can name several prefabs in different folders.
        let Some(sites) = by_name.get(full).or_else(|| by_name.get(stem)) else {
            report.not_found += 1;
            continue;
        };
        let mut best: Vec<RawPart> = Vec::new();
        for &site in sites {
            let found = sources.walk(site, &mut report.skipped);
            if found.len() > best.len() {
                best = found;
            }
        }
        let mut parts = Vec::with_capacity(best.len());
        for raw in best {
            let shape = match (raw.shape, raw.mesh) {
                (PartShape::Mesh { convex, .. }, Some(site)) => {
                    let index = *mesh_index.entry(site).or_insert_with(|| {
                        let mesh = sources
                            .mesh(site)
                            .ok()
                            .and_then(|(v, i)| TriMesh::new(v, &i));
                        mesh.map(|m| {
                            meshes.push(Arc::new(m));
                            (meshes.len() - 1) as u32
                        })
                    });
                    let Some(mesh) = index else {
                        report.broken_meshes += 1;
                        continue;
                    };
                    PartShape::Mesh { mesh, convex }
                }
                (shape, _) => shape,
            };
            let kind = match shape {
                PartShape::Box { .. } => 0,
                PartShape::Sphere { .. } => 1,
                PartShape::Capsule { .. } => 2,
                PartShape::Mesh { .. } => 3,
            };
            report.parts[kind] += 1;
            report.layers[(raw.layer & 31) as usize] += 1;
            parts.push(Part {
                layer: raw.layer,
                chain: raw.chain,
                shape,
            });
        }
        if parts.is_empty() {
            report.without_colliders += 1;
        } else {
            report.with_colliders += 1;
            prefabs.insert(*id, parts);
        }
    }
    report.meshes = meshes.len();
    report.triangles = meshes
        .iter()
        .map(|m: &Arc<TriMesh>| m.triangle_count())
        .sum();
    Ok((
        ColliderLibrary::new(input.build.clone(), prefabs, meshes),
        report,
    ))
}
