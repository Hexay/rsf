//! `SenseComponent`'s allies (`_alliesWeAreAwareOf`), line-of-sight traces and the smoke test.

use crate::cover::segment_sphere_intersection;
use crate::math::{self, V3};
use crate::senses::{Facts, Senses};
use crate::vision::{Dict, SightWorld};

/// `_alliesWeAreAwareOf` (first-seen times) and `spawnTime`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Allies {
    pub seen: Dict<f64>,
    pub spawn_time: f64,
}

impl Allies {
    /// port: Rust.Ai.Gen2.SenseComponent.InitShared
    /// (after `base.InitShared()`.)
    pub fn init_shared(&mut self, now: f64) {
        self.spawn_time = now;
    }

    /// The Tick step: a same-team entity in range is noted at its first sighting.
    pub fn note(&mut self, senses: &Senses, e: &Facts, now: f64) {
        if senses.in_same_team(e) && !self.seen.contains(e.id) {
            self.seen.insert(e.id, now);
        }
    }

    /// `alive(id)` = `IsValid()` and not a dead `BaseCombatEntity`; the rest are dropped.
    fn collect(&mut self, alive: impl Fn(u64) -> bool, keep: impl Fn(f64) -> bool, out: &mut Vec<u64>) {
        let mut gone = Vec::new();
        for (id, &t) in self.seen.iter() {
            if !alive(id) {
                gone.push(id);
            } else if keep(t) {
                out.push(id);
            }
        }
        for id in gone {
            self.seen.remove(id);
        }
    }

    /// port: Rust.Ai.Gen2.SenseComponent.GetPerceivedAllies
    pub fn perceived(&mut self, alive: impl Fn(u64) -> bool, out: &mut Vec<u64>) {
        self.collect(alive, |_| true, out);
    }

    /// port: Rust.Ai.Gen2.SenseComponent.GetInitialAllies
    /// Allies first seen within two max refresh intervals of the spawn.
    pub fn initial(&mut self, alive: impl Fn(u64) -> bool, max_refresh: f32, out: &mut Vec<u64>) {
        let spawn = self.spawn_time;
        let limit = f64::from(max_refresh * 2.0);
        self.collect(alive, |t| t - spawn <= limit, out);
    }
}

/// `Cross((to - from).NormalizeXZ(), up) * 0.5f * 2f`.
fn side(from: V3, to: V3) -> V3 {
    let c = math::cross(math::normalize_xz(math::sub(to, from)), [0.0, 1.0, 0.0]);
    c.map(|x| x * 0.5 * 2.0)
}

/// port: Rust.Ai.Gen2.SenseComponent.CanSeeFromAt
pub fn can_see_from_at(w: &mut impl SightWorld, potential: V3, target: V3) -> bool {
    let v = side(potential, target);
    if w.line_occluded(potential, math::add(target, v)) {
        return !w.line_occluded(potential, math::sub(target, v));
    }
    true
}

/// port: Rust.Ai.Gen2.SenseComponent.CanBeSeenAtFrom
pub fn can_be_seen_at_from(w: &mut impl SightWorld, potential: V3, target: V3) -> bool {
    let v = side(potential, target);
    if w.line_occluded(target, math::add(potential, v)) {
        return !w.line_occluded(target, math::sub(potential, v));
    }
    true
}

/// port: Rust.Ai.Gen2.SenseComponent.IsSightLineBrokenBySmoke
/// `smokes` = the `SmokeGrenade` positions of `GetSmokeAround(eye, 50)`, in its order;
/// `radius` = `AI.smokeGrenadeNpcRadius`.
pub fn sight_line_broken_by_smoke(eye: V3, point: V3, smokes: &[V3], radius: f32) -> bool {
    smokes.iter().any(|&s| segment_sphere_intersection(eye, point, s, radius))
}
