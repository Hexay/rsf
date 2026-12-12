//! Trigger colliders (`RawKind::Trigger`): every enabled `isTrigger` collider, `TerrainCollisionTrigger`
//! volumes and Prevent_Building triggers included, with their own meshes. They live in the `.trig`
//! sidecar beside `colliders5.bin` (`codec_triggers`), which older readers never open; a library
//! without one has none. Only queries that opt in (`QueryFilter::hit_triggers`) see them.

use std::collections::HashMap;
use std::sync::Arc;

use super::bake::MeshCache;
use super::destroy::{DestroyKind, Destroyer};
use super::walk::{RawPart, Site, Sources};
use super::{ColliderLibrary, Part, PartShape, Trs, place};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};
use crate::mesh::TriMesh;
use crate::shape::{Collider, Owner};

/// A destroying component (`destroy`) and the trigger parts under its GameObject.
#[derive(Clone, Debug, PartialEq)]
pub struct TriggerDestroyer {
    pub kind: DestroyKind,
    pub chain: Vec<Trs>,
    pub triggers: Vec<u32>,
}

#[derive(Default)]
pub(super) struct Triggers {
    /// Trigger mesh colliders' meshes; `Part`s here index this, not the library's.
    pub meshes: Vec<Arc<TriMesh>>,
    pub parts: HashMap<u32, Vec<Part>>,
    pub destroyers: HashMap<u32, Vec<TriggerDestroyer>>,
}

/// The bake's trigger collection, prefab by prefab.
#[derive(Default)]
pub(super) struct TriggerBake {
    index: HashMap<Site, Option<u32>>,
    pub set: Triggers,
    parts: Vec<Part>,
    raw_destroyers: Vec<Vec<u16>>,
    pub broken_meshes: usize,
}

impl TriggerBake {
    /// False when its mesh is broken (the part is dropped).
    pub fn add(&mut self, sources: &Sources<'_>, raw: RawPart) -> bool {
        let shape = match (raw.shape, raw.mesh) {
            (PartShape::Mesh { convex, .. }, Some(site)) => {
                let mut cache = MeshCache { index: &mut self.index, meshes: &mut self.set.meshes };
                let Some(mesh) = cache.get(sources, site) else {
                    self.broken_meshes += 1;
                    return false;
                };
                PartShape::Mesh { mesh, convex }
            }
            (shape, _) => shape,
        };
        self.parts.push(Part { layer: raw.layer, exclude_layers: raw.exclude_layers, chain: raw.chain, shape });
        self.raw_destroyers.push(raw.destroyers);
        true
    }

    /// Files the parts added since the last call under prefab `id`; `destroyers` is the prefab's
    /// full list, which `RawPart::destroyers` index.
    pub fn finish(&mut self, id: u32, destroyers: &[Destroyer]) {
        let parts = std::mem::take(&mut self.parts);
        let raw = std::mem::take(&mut self.raw_destroyers);
        if parts.is_empty() {
            return;
        }
        let mut by_destroyer: Vec<TriggerDestroyer> = destroyers
            .iter()
            .map(|d| TriggerDestroyer { kind: d.kind, chain: d.chain.clone(), triggers: Vec::new() })
            .collect();
        for (k, list) in raw.iter().enumerate() {
            list.iter().for_each(|&d| by_destroyer[usize::from(d)].triggers.push(k as u32));
        }
        by_destroyer.retain(|d| !d.triggers.is_empty());
        if !by_destroyer.is_empty() {
            self.set.destroyers.insert(id, by_destroyer);
        }
        self.set.parts.insert(id, parts);
    }

    /// The current prefab's trigger count so far: the next one's index.
    pub fn pending(&self) -> usize {
        self.parts.len()
    }

    pub fn count(&self) -> usize {
        self.set.parts.values().map(Vec::len).sum()
    }
}

impl ColliderLibrary {
    /// Prefab `id`'s trigger colliders at a placement or entity transform, as `instantiate` places
    /// solids (owner 0: a map static).
    pub fn instantiate_triggers(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3, owner: Owner, out: &mut Vec<Collider>) {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        let form = if owner == 0 { place::Form::Static } else { place::Form::Entity };
        for part in self.triggers.parts.get(&id).into_iter().flatten() {
            if let Some(geom) = place::place(&self.triggers.meshes, part, &root, None, form) {
                out.push(Collider { geom, layer: part.layer, owner, px: None });
            }
        }
    }

    /// Prefab `id`'s trigger colliders.
    pub fn triggers(&self, id: u32) -> &[Part] {
        self.triggers.parts.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn trigger_count(&self) -> usize {
        self.triggers.parts.values().map(Vec::len).sum()
    }

    pub(super) fn trigger_destroyers(&self, id: u32) -> &[TriggerDestroyer] {
        self.triggers.destroyers.get(&id).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
#[path = "triggers_tests.rs"]
mod tests;
