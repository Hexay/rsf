//! A map placement's nested entities (`reroot`) at a save load: `SaveRestore.ClearMapEntities`
//! kills each one the save brings back, and the save's entity spawns its own colliders; a kept one
//! (`DisableSave`, never saved) keeps its map colliders. The library knows no nested entity's
//! prefab, so a nested entity pairs with a saved entity at its position (`PAIR_DISTANCE`) whose
//! prefab has as many solid parts.

use std::collections::HashMap;

use super::reroot::reroot;
use super::{ColliderLibrary, Trs};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};

/// How far a saved entity may sit from its nested entity's detached GameObject.
pub const PAIR_DISTANCE: f32 = 0.01;

/// One map-nested entity: its detached GameObject's world position and its solid parts' indices in
/// the placement's prefab, in part order.
#[derive(Debug, Clone)]
pub struct NestedEntity {
    pub position: Vec3,
    pub parts: Vec<u32>,
}

impl ColliderLibrary {
    /// Prefab `id`'s nested entities at a placement, by first part (a GameObject's parts share
    /// its chain down to it).
    pub fn nested_entities(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3) -> Vec<NestedEntity> {
        let Some(parts) = self.prefab(id) else { return Vec::new() };
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        let mut out: Vec<(&[Trs], NestedEntity)> = Vec::new();
        for (i, part) in parts.iter().enumerate() {
            let level = self.reroot_level(id, i);
            let Some((_, at)) = reroot(part, &root, level) else { continue };
            let chain = &part.chain[..usize::from(level)];
            match out.iter_mut().find(|(c, _)| *c == chain) {
                Some((_, n)) => n.parts.push(i as u32),
                None => out.push((chain, NestedEntity { position: at.position, parts: vec![i as u32] })),
            }
        }
        out.into_iter().map(|(_, n)| n).collect()
    }

    /// For each nested entity, the index into `saved` (prefab, position) of the entity the save
    /// respawns it as, or `None` (kept, or the pairing missed: callers log those).
    pub fn pair_saved(&self, nested: &[NestedEntity], saved: &[(u32, Vec3)]) -> Vec<Option<usize>> {
        let cell = |p: Vec3| ((p.x.floor()) as i32, (p.y.floor()) as i32, (p.z.floor()) as i32);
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
                let mut hits: Vec<usize> = near.filter_map(|c| grid.get(&c)).flatten().copied().collect();
                hits.sort_unstable();
                let k = hits.into_iter().find(|&k| {
                    let (prefab, p) = saved[k];
                    !taken[k] && (p - n.position).length() <= PAIR_DISTANCE && self.prefab(prefab).map_or(0, <[_]>::len) == n.parts.len()
                })?;
                taken[k] = true;
                Some(k)
            })
            .collect()
    }
}
