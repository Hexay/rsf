//! `State_Search`: from spot to spot around where the target was lost, each guard away from the others; its clone
//! `SearchPastLKP` once past that place first, the way the guard faces.

use super::Voiceline;
use super::rush::nearest_ground;
use super::target::TargetEnv;
use crate::animal::env::Gait;
use crate::animal::eqs::{sample_navigable, sort_by_score_desc};
use crate::fsm::Status;
use crate::math::{self, V3};

const SITE: &str = "State_Search.TrySetSearchDestination";
/// `RustNavMeshAgent.Speeds.Sneak`.
const SNEAK: Gait = 0;

#[derive(Debug, Clone, PartialEq)]
pub struct Search {
    pub radius: f32,
    pub speed: Gait,
    /// `numCloseSearchesBeforeExpanding`: spots around the origin before it goes on from where it stands.
    pub close_searches: u32,
    pub origin: V3,
    pub iterations: u32,
}

impl Default for Search {
    fn default() -> Self {
        Self { radius: 10.0, speed: SNEAK, close_searches: 2, origin: [0.0; 3], iterations: 0 }
    }
}

impl Search {
    /// port: Rust.Ai.Gen2.State_Search.OnStateEnter
    pub fn enter(&mut self, env: &mut impl TargetEnv, predict: bool) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Search.OnStateEnter");
        let Some(target) = env.find_target() else { return Status::FAILURE };
        let Some(lkp) = env.target_lkp(false, true, true) else { return Status::FAILURE };
        let at = env.world_to_nav(lkp);
        let Some(origin) = nearest_ground(at, |p, max| env.sample_position(p, max)) else { return Status::FAILURE };
        self.origin = origin;
        if !self.try_set_destination(env, predict) {
            return Status::FAILURE;
        }
        if predict {
            env.bark(Voiceline::Lost);
        } else {
            for ally in env.perceived_allies() {
                env.trigger_search(ally.id, target);
            }
        }
        Status::NONE
    }

    /// The navmesh points the next spot is picked from, and whether they are on the navmesh.
    pub fn points(&self, env: &mut impl crate::animal::eqs::EqsEnv, next: V3) -> (Vec<V3>, bool) {
        if self.iterations >= self.close_searches {
            sample_navigable(env, next, self.radius, self.radius, 8)
        } else {
            sample_navigable(env, self.origin, self.radius, self.radius * 0.5, 16)
        }
    }

    /// port: Rust.Ai.Gen2.State_Search.TrySetSearchDestination
    fn try_set_destination(&mut self, env: &mut impl TargetEnv, predict: bool) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Search.TrySetSearchDestination");
        let next = env.nav_position();
        let (points, connected) = self.points(env, next);
        let Some(lkp) = env.target_lkp(false, true, true) else { return false };
        let lkp = env.world_to_nav(lkp);
        let forward = env.forward();
        let forward = env.world_to_nav_dir(forward);
        let at = env.owner_position();
        let others = env.other_scientists(at, self.radius * 3.0);
        let mut scored = Vec::with_capacity(points.len());
        for p in points {
            let score = if predict {
                self.ahead(p, lkp, forward)
            } else {
                apart(env.nav_to_world(p), &others, env.draw_value(SITE))
            };
            scored.push((p, score));
        }
        sort_by_score_desc(&mut scored);
        for (p, _) in scored {
            let Some(spot) = (if connected { Some(p) } else { env.sample_position(p, 3.5) }) else { continue };
            let world = env.nav_to_world(spot);
            if !env.in_water(world) && !too_near(spot, next) && env.set_destination(spot, true, self.speed) {
                self.iterations += 1;
                env.set_crouching(self.speed == SNEAK);
                return true;
            }
        }
        false
    }

    /// The score of a spot past the last known place: the way the guard faces counts three times.
    pub fn ahead(&self, p: V3, lkp: V3, forward: V3) -> f32 {
        let w = f64::from;
        let way = math::remap_clamped(math::dot(forward, math::normalize_xz(math::sub(p, lkp))), -1.0, 1.0, 0.0, 1.0);
        let far = math::remap_clamped(math::distance(p, lkp), 0.0, self.radius, 0.0, 1.0);
        (w((w(way) * 3.0) as f32) + w(far)) as f32
    }

    /// port: Rust.Ai.Gen2.State_Search.OnStateUpdate
    pub fn update(&mut self, env: &mut impl TargetEnv, predict: bool, looping: bool) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Search.OnStateUpdate");
        if let Some(&end) = env.last_valid_path().last() {
            let way = math::normalized(math::sub(end, env.nav_position()));
            let way = env.nav_to_world_dir(way);
            env.set_override_direction(Some(way));
        }
        if env.has_path() {
            return Status::NONE;
        }
        if !looping {
            return Status::SUCCESS;
        }
        if self.try_set_destination(env, predict) { Status::NONE } else { Status::FAILURE }
    }

    /// port: Rust.Ai.Gen2.State_Search.OnStateExit
    pub fn exit(&mut self, env: &mut impl TargetEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Search.OnStateExit");
        self.iterations = 0;
        env.reset_path();
        env.set_override_direction(None);
        env.set_crouching(false);
    }
}

pub fn too_near(spot: V3, next: V3) -> bool {
    math::distance(spot, next) < 2.0
}

/// The score of a spot (world space): its distance to where each other scientist is or heads, and a hundredth of a draw.
pub fn apart(p: V3, others: &[V3], draw: f32) -> f32 {
    let w = f64::from;
    let sum = others.iter().fold(0.0, |sum, &o| (w(sum) + w(math::distance(o, p))) as f32);
    (w(sum) + w(draw) * w(0.01_f32)) as f32
}
