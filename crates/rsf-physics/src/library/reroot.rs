//! Map-nested entities: `BaseEntity.SpawnAsMapEntity` sets `transform.parent = null` on the first
//! `BaseEntity` GameObject below a map placement's root (one with no entity above it), so its
//! colliders hang off a new root at that GameObject's world position and rotation, its
//! `localScale` the old `lossyScale`. Unity then derives `lossyScale` again from that root:
//! `sentry.bandit.static` in fishing_village_a gets 1+4 ulp where the monument chain gives 1+2
//! (PHYSICS.md § Sphere sweeps, capsules). Only map statics (owner 0) take it.

use super::place::pose;
use super::{ColliderLibrary, Part, Trs};
use crate::math::lossy::lossy_scale;
use crate::math::unity::normalize_on_store;

impl ColliderLibrary {
    /// The chain length down to prefab `id`'s part `index`'s map-nested entity GameObject; 0
    /// without one (or in a bake that predates the `RERT` section).
    pub fn reroot_level(&self, id: u32, index: usize) -> u8 {
        self.reroots.get(&id).and_then(|l| l.get(index)).copied().unwrap_or(0)
    }

    /// Whether `part` (one of prefab `id`'s, e.g. a `PlacedPart::part`) hangs under a map-nested
    /// entity: vanilla's `SaveRestore.ClearMapEntities` kills it at a save load and the save's own
    /// entity brings its colliders back. TODO(exact): the `DisableSave` ones it keeps (map_entities.rs).
    pub fn map_entity_part(&self, id: u32, part: &Part) -> bool {
        let parts = self.prefab(id).unwrap_or_default();
        parts.iter().position(|p| std::ptr::eq(p, part)).is_some_and(|i| self.reroot_level(id, i) != 0)
    }

    /// Prefab `id`'s part `index` under `root`, re-rooted at its map-nested entity (`None`: none).
    pub(super) fn rerooted(&self, id: u32, index: usize, part: &Part, root: &Trs) -> Option<(Part, Trs)> {
        reroot(part, root, self.reroot_level(id, index))
    }
}

/// `part`'s chain cut at `level`: the rest under the entity GameObject's detached transform.
pub(super) fn reroot(part: &Part, root: &Trs, level: u8) -> Option<(Part, Trs)> {
    let k = usize::from(level);
    if k == 0 || k > part.chain.len() {
        return None;
    }
    let (levels, position, rotation) = pose(&part.chain[..k], root);
    let scale = lossy_scale(levels.iter().map(|l| (l.rotation, l.scale)), rotation);
    // the detached transform stores its world rotation: 15 probes exact with the store-normalise, 11 without
    let rotation = normalize_on_store(rotation);
    let rest = Part { layer: part.layer, exclude_layers: part.exclude_layers, chain: part.chain[k..].to_vec(), shape: part.shape };
    Some((rest, Trs { position, rotation, scale }))
}
