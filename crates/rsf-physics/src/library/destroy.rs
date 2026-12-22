//! Prefab components that remove part of a placement in their `Start` at world load:
//! `RandomDestroy` (a position-seeded coin flip) and `DestroyIfInMonumentNoBuildZone`. Each one
//! destroys its GameObject's subtree, so the library keeps, per prefab, the GameObject's chain and
//! the indices of the solid, terrain-ignore and Prevent_Building parts under it.

use super::{ColliderLibrary, Trs, place};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DestroyKind {
    Random { seed: u32, probability: f32 },
    NoBuildZone,
}

/// One destroying component and the parts its GameObject's subtree holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Destroyer {
    pub kind: DestroyKind,
    /// The component's GameObject below the root, as `Part::chain`.
    pub chain: Vec<Trs>,
    pub solids: Vec<u32>,
    pub ignores: Vec<u32>,
    pub prevent: Vec<u32>,
}

/// Part indices a placement loses, per list, sorted and distinct.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Destroyed {
    pub solids: Vec<u32>,
    pub ignores: Vec<u32>,
    pub prevent: Vec<u32>,
    /// Trigger parts (`ColliderLibrary::triggers` order).
    pub triggers: Vec<u32>,
    /// `WaterVisibilityTrigger` volumes (`ColliderLibrary::water_ignores` order).
    pub water: Vec<u32>,
}

impl Destroyer {
    /// The component's `transform.position` under a placement's (store-normalised) root.
    pub fn position(&self, root: &Trs) -> Vec3 {
        place::chain_position(&self.chain, root)
    }
}

impl Destroyed {
    pub fn is_empty(&self) -> bool {
        self.solids.is_empty() && self.ignores.is_empty() && self.prevent.is_empty() && self.triggers.is_empty() && self.water.is_empty()
    }
}

/// Whether a destroying component at `at` removes its subtree.
fn fires(kind: DestroyKind, at: Vec3, world_seed: u32, no_build: &impl Fn(Vec3) -> bool) -> bool {
    match kind {
        DestroyKind::Random { seed, probability } => {
            let mut s = position_seed(at, world_seed.wrapping_add(seed));
            seed_value(&mut s) <= probability
        }
        DestroyKind::NoBuildZone => no_build(at),
    }
}

/// port: SeedEx.Seed(Vector3,uint) — Mono sums in f64 and converts that unrounded.
pub fn position_seed(pos: Vec3, base: u32) -> u32 {
    let sum = f64::from(pos.x) * 10.0 + f64::from(pos.y) * 100.0 + f64::from(pos.z) * 1000.0;
    base.wrapping_add(rsf_cast::f64_u32(sum))
}

/// port: SeedRandom.Xorshift01
pub fn seed_value(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed as f32 * 2.328_306_4e-10
}
impl ColliderLibrary {
    pub fn destroyers(&self, id: u32) -> &[Destroyer] {
        self.destroyers.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn set_destroyers(&mut self, id: u32, list: Vec<Destroyer>) {
        self.destroyers.insert(id, list);
    }

    pub fn destroyer_count(&self) -> usize {
        self.destroyers.values().map(Vec::len).sum()
    }

    /// `World.Seed` of a baked map (`map_key`); `None` for a map the bake was not given.
    pub fn world_seed(&self, map: u64) -> Option<u32> {
        self.seeds.get(&map).copied()
    }

    pub fn set_world_seed(&mut self, map: u64, seed: u32) {
        self.seeds.insert(map, seed);
    }

    /// What prefab `id`'s destroying components remove at this placement.
    /// port: RandomDestroy.Start — `no_build(position)` is
    /// `ConstructionErrors.IsBuildBlockedByMonument`.
    /// port: DestroyIfInMonumentNoBuildZone.Start
    pub fn destroyed(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3, world_seed: u32, no_build: impl Fn(Vec3) -> bool) -> Destroyed {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        let mut out = Destroyed::default();
        for d in self.destroyers(id) {
            if fires(d.kind, d.position(&root), world_seed, &no_build) {
                out.solids.extend(&d.solids);
                out.ignores.extend(&d.ignores);
                out.prevent.extend(&d.prevent);
            }
        }
        for (list, gone) in [(&self.triggers, &mut out.triggers), (&self.water, &mut out.water)] {
            for d in list.destroyers.get(&id).into_iter().flatten() {
                if fires(d.kind, place::chain_position(&d.chain, &root), world_seed, &no_build) {
                    gone.extend(&d.triggers);
                }
            }
        }
        out.normalize();
        out
    }
}

impl Destroyed {
    /// Adds `other`'s removals, keeping every list sorted and deduplicated.
    pub fn merge(&mut self, other: Destroyed) {
        self.solids.extend(other.solids);
        self.ignores.extend(other.ignores);
        self.prevent.extend(other.prevent);
        self.triggers.extend(other.triggers);
        self.water.extend(other.water);
        self.normalize();
    }

    fn normalize(&mut self) {
        for v in [&mut self.solids, &mut self.ignores, &mut self.prevent, &mut self.triggers, &mut self.water] {
            v.sort_unstable();
            v.dedup();
        }
    }
}

/// Removes `removed` (sorted indices relative to `start`) from `v[start..]`.
pub fn drop_indices<T>(v: &mut Vec<T>, start: usize, removed: &[u32]) {
    if removed.is_empty() {
        return;
    }
    let mut i = 0usize;
    let mut k = 0usize;
    v.retain(|_| {
        let keep = i < start || removed.get(k).is_none_or(|&r| r as usize != i - start);
        if i >= start && !keep {
            k += 1;
        }
        i += 1;
        keep
    });
}
