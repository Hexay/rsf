//! The trigger side lists beside the solid parts: Prevent_Building colliders (monument no-build
//! volumes; every query but `DeployVolume`'s, `QueryTriggerInteraction.Collide`, ignores
//! triggers) and `TerrainCollisionTrigger` volumes.

use super::{ColliderLibrary, Part, Trs, place};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};
use crate::shape::Collider;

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

    /// Prefab `id`'s Prevent_Building colliders at a placement (owner 0), each with its monument
    /// name, as `instantiate` places colliders.
    pub fn instantiate_prevent(
        &self,
        id: u32,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        out: &mut Vec<(Collider, String)>,
    ) {
        let root = Trs {
            position,
            rotation: normalize_on_store(rotation),
            scale,
        };
        for (part, monument) in self.prevent.get(&id).into_iter().flatten() {
            if let Some(geom) = place::place(&self.meshes, part, &root, None, place::Form::Static) {
                out.push((Collider { geom, layer: part.layer, owner: 0, px: None }, monument.clone()));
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

    pub fn prevent_count(&self) -> usize {
        self.prevent.values().map(Vec::len).sum()
    }
}
