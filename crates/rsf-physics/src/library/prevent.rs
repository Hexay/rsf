//! Prevent_Building triggers (monument no-build volumes): kept out of the solid parts, since
//! every query but `DeployVolume`'s (`QueryTriggerInteraction.Collide`) ignores triggers.

use super::{ColliderLibrary, Part, Trs, place};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};
use crate::shape::Collider;

impl ColliderLibrary {
    /// Prefab `id`'s Prevent_Building triggers at a placement (owner 0), each with its monument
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
            if let Some(geom) = place::place(&self.meshes, part, &root) {
                out.push((Collider { geom, layer: part.layer, owner: 0 }, monument.clone()));
            }
        }
    }

    /// Prefab `id`'s Prevent_Building triggers.
    pub fn prevent(&self, id: u32) -> &[(Part, String)] {
        self.prevent.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn prevent_count(&self) -> usize {
        self.prevent.values().map(Vec::len).sum()
    }

    /// Sets prefab `id`'s Prevent_Building triggers (fixtures).
    pub fn set_prevent(&mut self, id: u32, parts: Vec<(Part, String)>) {
        self.prevent.insert(id, parts);
    }
}
