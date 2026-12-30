//! The bake's `BiomeVisuals` collection (`biome_visuals`), prefab by prefab: the active
//! variants' library part indices and the inactive variants' own solids and meshes.

use std::collections::HashMap;
use std::sync::Arc;

use crate::mesh::TriMesh;
use super::PartShape;
use super::biome_visuals::{BiomeSet, BiomeSwitch};
use super::mesh_cache::MeshCache;
use super::surfaces::Surfaces;
use super::walk::{BiomeWalk, RawKind, RawPart, Site, Sources};
use super::Part;

/// Which library list an active variant's part went to.
#[derive(Clone, Copy)]
pub(super) enum Listed {
    Solid,
    Ignore,
    Prevent,
    Trigger,
}

#[derive(Default)]
pub(super) struct BiomeBake {
    index: HashMap<Site, Option<u32>>,
    pub set: BiomeSet,
    /// The variant meshes, which the parts index from 0 (`ColliderLibrary::adopt_biomes`).
    pub meshes: Vec<Arc<TriMesh>>,
    switches: Vec<BiomeSwitch>,
    /// Per switch and variant the surface name of each of its `parts`.
    names: Vec<Vec<Vec<String>>>,
    pub broken_meshes: usize,
    /// An inactive variant's triggers, volumes and Prevent_Building colliders: not kept.
    pub skipped: usize,
    /// Switches with `EnvironmentVolumeOverrides` (read as the biome map: `BiomeSwitch::choice`).
    pub env_overrides: usize,
}

impl BiomeBake {
    /// Starts a prefab: its switches, and its inactive variants' solids.
    pub fn start(&mut self, sources: &Sources<'_>, walk: BiomeWalk) {
        self.switches = walk.switches;
        self.names = self.switches.iter().map(|s| vec![Vec::new(); s.variants.len()]).collect();
        for raw in walk.variant_parts {
            self.add_variant(sources, raw);
        }
    }

    fn add_variant(&mut self, sources: &Sources<'_>, raw: RawPart) {
        let Some((s, v)) = raw.biome else { return };
        if raw.kind != RawKind::Solid {
            self.skipped += 1;
            return;
        }
        let shape = match (raw.shape, raw.mesh) {
            (PartShape::Mesh { convex, .. }, Some(site)) => {
                let mut cache = MeshCache { index: &mut self.index, meshes: &mut self.meshes };
                let Some(mesh) = cache.get(sources, site) else {
                    self.broken_meshes += 1;
                    return;
                };
                PartShape::Mesh { mesh, convex }
            }
            (shape, _) => shape,
        };
        let material = raw.material.and_then(|site| sources.material(site));
        let variant = &mut self.switches[usize::from(s)].variants[usize::from(v)];
        variant.parts.push(Part { layer: raw.layer, exclude_layers: raw.exclude_layers, chain: raw.chain, shape });
        variant.materials.push(material);
        let name = raw.material.and_then(|site| sources.material_name(site)).unwrap_or_default();
        self.names[usize::from(s)][usize::from(v)].push(name);
    }

    /// Notes a library part (`index` in its list) of an active variant.
    pub fn listed(&mut self, tag: Option<(u16, u8)>, list: Listed, index: usize) {
        let Some((s, v)) = tag else { return };
        let variant = &mut self.switches[usize::from(s)].variants[usize::from(v)];
        let to = match list {
            Listed::Solid => &mut variant.solids,
            Listed::Ignore => &mut variant.ignores,
            Listed::Prevent => &mut variant.prevent,
            Listed::Trigger => &mut variant.triggers,
        };
        to.push(index as u32);
    }

    /// Files the prefab's switches that change anything.
    pub fn finish(&mut self, id: u32, surfaces: &mut Surfaces) {
        let mut kept: Vec<_> = std::mem::take(&mut self.switches).into_iter().zip(std::mem::take(&mut self.names)).collect();
        kept.retain(|(s, _)| s.variants.iter().any(|v| !v.parts.is_empty() || !v.solids.is_empty() || !v.ignores.is_empty() || !v.prevent.is_empty() || !v.triggers.is_empty()));
        let (switches, names): (Vec<_>, Vec<_>) = kept.into_iter().unzip();
        for (s, variants) in (0u16..).zip(names) {
            (0u8..).zip(variants).for_each(|(v, n)| surfaces.insert_variant(id, s, v, &n));
        }
        if !switches.is_empty() {
            self.env_overrides += switches.iter().filter(|s| !s.env.is_empty()).count();
            self.set.switches.insert(id, switches);
        }
    }
}
