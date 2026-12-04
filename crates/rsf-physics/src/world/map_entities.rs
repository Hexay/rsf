//! Map-nested entities' statics: built with the map, released at a save load for each one the
//! save respawns (library/map_entities.rs), so its entity colliders don't duplicate them.

use std::sync::OnceLock;

use super::PhysicsWorld;
use crate::library::{ColliderLibrary, NestedEntity};
use crate::math::Vec3;

#[derive(Default)]
pub(super) struct MapEntities {
    /// (placement prefab, nested entity, its static indices).
    nested: Vec<(u32, NestedEntity, Vec<u32>)>,
    /// Released statics, one bit each; unset until a save load.
    released: OnceLock<Vec<u64>>,
}

impl MapEntities {
    pub(super) fn push(&mut self, placement: u32, n: NestedEntity, statics: Vec<u32>) {
        self.nested.push((placement, n, statics));
    }
}

impl PhysicsWorld {
    /// Whether static `i` takes part in queries (not a released map-nested entity's).
    pub(super) fn static_live(&self, i: u32) -> bool {
        self.map_entities.released.get().is_none_or(|r| r.get(i as usize / 64).is_none_or(|w| w & (1 << (i % 64)) == 0))
    }

    /// Releases the statics of every map-nested entity paired with one of the save's entities
    /// `saved` (prefab, position); once per world. Returns the unpaired ones (placement prefab,
    /// entity), kept.
    pub fn release_map_entities(&self, library: &ColliderLibrary, saved: &[(u32, Vec3)]) -> Vec<(u32, NestedEntity)> {
        let nested: Vec<NestedEntity> = self.map_entities.nested.iter().map(|(_, n, _)| n.clone()).collect();
        let pairs = library.pair_saved(&nested, saved);
        let mut bits = vec![0u64; self.statics.len().div_ceil(64)];
        let mut unpaired = Vec::new();
        for ((placement, n, statics), pair) in self.map_entities.nested.iter().zip(pairs) {
            match pair {
                Some(_) => statics.iter().for_each(|&i| bits[i as usize / 64] |= 1 << (i % 64)),
                None => unpaired.push((*placement, n.clone())),
            }
        }
        let _ = self.map_entities.released.set(bits);
        unpaired
    }
}
