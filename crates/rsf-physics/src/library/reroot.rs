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

/// An entity GameObject nested in a prefab: its chain, and the prefab's solid parts and triggers under it.
#[derive(Debug, Clone)]
pub struct Nested {
    pub chain: Vec<Trs>,
    pub parts: Vec<u32>,
    pub triggers: Vec<u32>,
}

impl ColliderLibrary {
    /// Whether an entity nested in prefab `id` has solid parts.
    pub fn has_nested(&self, id: u32) -> bool {
        self.reroots.contains_key(&id)
    }

    /// Prefab `id`'s nested entities with solid parts, by first part (a GameObject's parts share its chain down to it).
    pub fn nested(&self, id: u32) -> Vec<Nested> {
        let mut out: Vec<Nested> = Vec::new();
        for (i, part) in self.prefab(id).unwrap_or_default().iter().enumerate() {
            let level = usize::from(self.reroot_level(id, i));
            if level == 0 || level > part.chain.len() {
                continue;
            }
            let chain = &part.chain[..level];
            match out.iter_mut().find(|n| n.chain == chain) {
                Some(n) => n.parts.push(i as u32),
                None => out.push(Nested { chain: chain.to_vec(), parts: vec![i as u32], triggers: Vec::new() }),
            }
        }
        for (k, t) in self.triggers(id).iter().enumerate() {
            if let Some(n) = out.iter_mut().find(|n| t.chain.starts_with(&n.chain)) {
                n.triggers.push(k as u32);
            }
        }
        out
    }

    /// `n`'s transform once its parent is null, the placement at `root`.
    pub fn detached(&self, n: &Nested, root: &Trs) -> Trs {
        detach(&n.chain, root)
    }

    /// The chain length down to prefab `id`'s part `index`'s map-nested entity GameObject; 0
    /// without one (or in a bake that predates the `RERT` section).
    pub fn reroot_level(&self, id: u32, index: usize) -> u8 {
        self.reroots.get(&id).and_then(|l| l.get(index)).copied().unwrap_or(0)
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
    let rest = Part { layer: part.layer, exclude_layers: part.exclude_layers, chain: part.chain[k..].to_vec(), shape: part.shape };
    Some((rest, detach(&part.chain[..k], root)))
}

/// The GameObject at `chain` under `root` after `transform.parent = null`.
fn detach(chain: &[Trs], root: &Trs) -> Trs {
    let (levels, position, rotation) = pose(chain, root);
    let scale = lossy_scale(levels.iter().map(|l| (l.rotation, l.scale)), rotation);
    // the detached transform stores its world rotation: 15 probes exact with the store-normalise, 11 without
    Trs { position, rotation: normalize_on_store(rotation), scale }
}
