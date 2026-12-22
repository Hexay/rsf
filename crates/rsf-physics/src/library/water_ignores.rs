//! `WaterVisibilityTrigger` volumes (underwater labs, boat hulls): inside one there is no water for
//! `WaterCollision.GetIgnore`. Each is its GameObject's trigger collider, as `TerrainCollisionTrigger`'s
//! (`behaviours::TerrainVolume`). They live in the `.wvis` sidecar, in the `.trig` one's format.

use std::path::{Path, PathBuf};

use super::{ColliderLibrary, Part, Trs};
use crate::math::{Quat, Vec3};
use crate::shape::{Collider, Owner};

impl ColliderLibrary {
    /// Prefab `id`'s volumes at a placement or entity transform (owner 0: a map static).
    pub fn instantiate_water_ignores(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3, owner: Owner, out: &mut Vec<Collider>) {
        self.water.instantiate(id, Trs { position, rotation, scale }, owner, out);
    }

    pub fn water_ignores(&self, id: u32) -> &[Part] {
        self.water.parts.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn water_ignore_count(&self) -> usize {
        self.water.parts.values().map(Vec::len).sum()
    }

    /// The `.wvis` sidecar beside a `colliders5.bin`.
    pub fn water_ignores_path(colliders: &Path) -> PathBuf {
        colliders.with_extension("wvis")
    }
}
