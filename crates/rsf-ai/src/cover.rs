//! `NpcCoverManager`: the cover grid and which entity holds which cover. Covers are the host's
//! handles (`Cover` values, `CoverComponent`s); finding them (`GetCoversAround`) isn't ported.

use rsf_nav::dict::Dict;

use crate::math::{self, V3};
use crate::spatial::Grid;

pub type CoverId = u64;
pub type CoverComponentId = u64;

pub trait CoverEnv {
    /// `BaseNetworkable.IsValid()`.
    fn is_valid(&mut self, id: u64) -> bool;
    /// `entity is BaseCombatEntity c && c.IsDead()`.
    fn is_dead_combat(&mut self, id: u64) -> bool;
}

pub struct CoverManager {
    pub grid: Grid<CoverComponentId>,
    pub cover_to_entity: Dict<CoverId, u64>,
    pub entity_to_cover: Dict<u64, CoverId>,
}

impl Default for CoverManager {
    fn default() -> Self {
        Self { grid: Grid::new(32, 8096.0), cover_to_entity: Dict::default(), entity_to_cover: Dict::default() }
    }
}

fn set<K: PartialEq, V>(d: &mut Dict<K, V>, k: K, v: V) {
    match d.get_mut(&k) {
        Some(x) => *x = v,
        None => {
            d.try_add(k, v);
        }
    }
}

impl CoverManager {
    /// port: Rust.Ai.Gen2.NpcCoverManager.Add
    pub fn add(&mut self, cover: CoverComponentId, position: V3) {
        self.grid.add(cover, position[0], position[2]);
    }

    /// port: Rust.Ai.Gen2.NpcCoverManager.Remove
    pub fn remove(&mut self, cover: CoverComponentId) {
        self.grid.remove(&cover);
    }

    /// port: Rust.Ai.Gen2.NpcCoverManager.TryGetCover
    pub fn try_get_cover(&self, entity: u64) -> Option<CoverId> {
        self.entity_to_cover.get(&entity).copied()
    }

    /// port: Rust.Ai.Gen2.NpcCoverManager.Reserve
    pub fn reserve(&mut self, cover: CoverId, entity: u64) {
        if let Some(c) = self.try_get_cover(entity) {
            self.release(c);
        }
        set(&mut self.cover_to_entity, cover, entity);
        set(&mut self.entity_to_cover, entity, cover);
    }

    /// port: Rust.Ai.Gen2.NpcCoverManager.Release
    /// Gotcha: vanilla's indexer throws on an unreserved cover; here it's a no-op.
    pub fn release(&mut self, cover: CoverId) {
        let Some(&e) = self.cover_to_entity.get(&cover) else { return };
        self.entity_to_cover.remove(&e);
        self.cover_to_entity.remove(&cover);
    }

    /// port: Rust.Ai.Gen2.NpcCoverManager.Tick
    pub fn tick(&mut self, env: &mut impl CoverEnv) {
        let held: Vec<u64> = self.entity_to_cover.iter().map(|(&e, _)| e).collect();
        let gone: Vec<u64> = held.into_iter().filter(|&e| !env.is_valid(e) || env.is_dead_combat(e)).collect();
        for e in gone {
            if let Some(c) = self.try_get_cover(e) {
                self.release(c);
            }
        }
    }
}

fn sqr(v: V3) -> f32 {
    math::dot(v, v)
}

/// port: Rust.Ai.Gen2.NpcCoverManager.SegmentSphereIntersection
pub fn segment_sphere_intersection(start: V3, end: V3, center: V3, radius: f32) -> bool {
    let d = math::sub(end, start);
    if sqr(d) == 0.0 {
        return false;
    }
    let r2 = radius * radius;
    let a_in = sqr(math::sub(start, center)) <= r2;
    let b_in = sqr(math::sub(end, center)) <= r2;
    if (a_in && b_in) || (a_in ^ b_in) {
        return true;
    }
    let f = math::sub(start, center);
    let a = math::dot(d, d);
    let b = 2.0 * math::dot(f, d);
    let c = (f64::from(math::dot(f, f)) - f64::from(r2)) as f32;
    let mut disc = (f64::from(b) * f64::from(b) - 4.0 * f64::from(a) * f64::from(c)) as f32;
    if disc.abs() < f32::from_bits(1) {
        disc = 0.0;
    }
    if disc < 0.0 {
        return false;
    }
    let s = disc.sqrt();
    let t1 = ((-f64::from(b) - f64::from(s)) / (2.0 * f64::from(a))) as f32;
    let t2 = ((-f64::from(b) + f64::from(s)) / (2.0 * f64::from(a))) as f32;
    (0.0..=1.0).contains(&t1) || (0.0..=1.0).contains(&t2)
}

/// port: Rust.Ai.Gen2.NpcCoverManager.DoesPathIntersectTarget
pub fn does_path_intersect_target(corners: &[V3], target: V3, radius: f32) -> bool {
    corners.windows(2).any(|w| segment_sphere_intersection(w[0], w[1], target, radius))
}
