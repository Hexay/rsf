//! A map placement's nested entities (`reroot`) at a save load: `SaveRestore.ClearMapEntities`
//! kills each one the save brings back, and the save's entity spawns its own colliders; a kept one
//! (`DisableSave`, never saved) keeps its map colliders. The library knows no nested entity's
//! prefab, so a nested entity pairs with a saved entity at its position (`PAIR_DISTANCE`), one
//! whose prefab has as many solid parts first.

use std::collections::HashMap;

use super::place::chain_position;
use super::reroot::Nested;
use super::{ColliderLibrary, Trs};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};

/// How far a saved entity may sit from its nested entity's detached GameObject.
pub const PAIR_DISTANCE: f32 = 0.01;

/// One map-nested entity: its detached GameObject's world position, its solid parts' and trigger
/// parts' indices in the placement's prefab (`prefab`, `triggers` order).
#[derive(Debug, Clone)]
pub struct NestedEntity {
    pub position: Vec3,
    pub parts: Vec<u32>,
    pub triggers: Vec<u32>,
}

/// A nested entity's saved counterpart; `same_parts` false: the only one at its position, its
/// prefab's part count differs (a nested entity inside it, or server preprocessing).
#[derive(Debug, Clone, Copy)]
pub struct Pair {
    pub saved: usize,
    pub same_parts: bool,
}

/// How a save load's pairing went: released count, the ones paired by position alone (placement
/// prefab, entity, saved prefab) and the unpaired, kept ones (placement prefab, entity).
#[derive(Debug, Default)]
pub struct PairReport {
    pub released: usize,
    pub loose: Vec<(u32, NestedEntity, u32)>,
    pub kept: Vec<(u32, NestedEntity)>,
}

impl PairReport {
    pub fn add(&mut self, placement: u32, n: &NestedEntity, pair: Option<Pair>, saved: &[(u32, Vec3)]) {
        match pair {
            Some(p) => {
                self.released += 1;
                if !p.same_parts {
                    self.loose.push((placement, n.clone(), saved[p.saved].0));
                }
            }
            None => self.kept.push((placement, n.clone())),
        }
    }
}

impl ColliderLibrary {
    /// Prefab `id`'s nested entities (`nested`) at a placement.
    pub fn nested_entities(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3) -> Vec<NestedEntity> {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        let at = |n: Nested| NestedEntity { position: chain_position(&n.chain, &root), parts: n.parts, triggers: n.triggers };
        self.nested(id).into_iter().map(at).collect()
    }

    /// For each nested entity, the saved entity (index into `saved`: prefab, position) the save
    /// respawns it as, or `None` (kept, or the pairing missed: callers log those).
    pub fn pair_saved(&self, nested: &[NestedEntity], saved: &[(u32, Vec3)]) -> Vec<Option<Pair>> {
        let cell = |p: Vec3| ((p.x.floor()) as i32, (p.y.floor()) as i32, (p.z.floor()) as i32); // as-ok: our own grid
        let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
        for (k, (_, p)) in saved.iter().enumerate() {
            grid.entry(cell(*p)).or_default().push(k);
        }
        let mut taken = vec![false; saved.len()];
        nested
            .iter()
            .map(|n| {
                let (x, y, z) = cell(n.position);
                let near = (-1..=1).flat_map(|dx| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| (x + dx, y + dy, z + dz))));
                let mut hits: Vec<usize> = near.filter_map(|c| grid.get(&c)).flatten().copied().filter(|&k| !taken[k] && (saved[k].1 - n.position).length() <= PAIR_DISTANCE).collect();
                hits.sort_unstable();
                let same = |k: &usize| self.prefab(saved[*k].0).map_or(0, <[_]>::len) == n.parts.len();
                let pair = match hits.iter().find(|k| same(k)) {
                    Some(&saved) => Pair { saved, same_parts: true },
                    None => Pair { saved: *hits.first()?, same_parts: false },
                };
                taken[pair.saved] = true;
                Some(pair)
            })
            .collect()
    }
}
