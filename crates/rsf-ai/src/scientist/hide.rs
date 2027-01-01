//! `State_MoveToCoverHiddenFromTarget` (GoHide): to the best nearby spot its target can't see,
//! else to a cover point of the information zone; `Failure` where every spot is in sight.

use super::target::{Payload, TargetEnv};
use crate::animal::env::Gait;
use crate::animal::eqs::{sample_navigable, sort_by_score_desc};
use crate::fsm::Status;
use crate::math::{self, V3};

/// `RustNavMeshAgent.Speeds.Walk` / `.Sprint`.
const WALK: Gait = 1;
const SPRINT: Gait = 4;
/// What of a hiding guard must be out of sight.
pub const HIDDEN_HEIGHT: V3 = [0.0, 1.1, 0.0];

#[derive(Debug, Clone, PartialEq)]
pub struct Hide {
    pub search_radius: f32,
    pub walk_before_sprint: f32,
    pub speed: Gait,
    pub remaining_walk: Option<f64>,
    /// `lastChosenHidingSpotNS`, kept over entries.
    pub last_spot: Option<V3>,
    pub held_cover: Option<u64>,
}

impl Default for Hide {
    fn default() -> Self {
        Self { search_radius: 8.0, walk_before_sprint: 1.0, speed: WALK, remaining_walk: None, last_spot: None, held_cover: None }
    }
}

impl Hide {
    /// port: Rust.Ai.Gen2.State_MoveToCoverHiddenFromTarget.OnStateEnter
    pub fn enter(&mut self, env: &mut impl TargetEnv, payload: &Payload) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToCoverHiddenFromTarget.OnStateEnter");
        if let Some(t) = payload.entity {
            env.set_target(t);
            env.forget_noises();
        }
        let Some(lkp) = env.target_lkp(true, false, true) else { return Status::FAILURE };
        if self.hide_in_sight_shadow(env, lkp) || self.hide_at_cover_point(env, lkp) {
            self.remaining_walk = Some(f64::from(self.walk_before_sprint));
            return Status::NONE;
        }
        Status::FAILURE
    }

    fn hide_in_sight_shadow(&mut self, env: &mut impl TargetEnv, lkp: V3) -> bool {
        let (target, next) = (env.world_to_nav(lkp), env.nav_position());
        let (points, connected) = sample_navigable(env, next, self.search_radius, self.search_radius * 0.5, 16);
        for (p, _) in self.ranked(points, target, next, |p| env.closest_edge(p)) {
            let Some(spot) = (if connected { Some(p) } else { env.sample_position(p, 3.5) }) else { continue };
            if self.hides_at(env, spot, lkp) && env.set_destination(spot, true, self.speed) {
                self.last_spot = Some(spot);
                return true;
            }
        }
        false
    }

    /// The sampled points, best first. Close to or far from the target: away from it; between: away
    /// from the last spot. Walls (`closest_edge`) draw.
    pub fn ranked(&self, points: Vec<V3>, target: V3, next: V3, mut closest_edge: impl FnMut(V3) -> Option<V3>) -> Vec<(V3, f32)> {
        let from = if !(20.0..=50.0).contains(&math::distance(target, next)) { Some(target) } else { self.last_spot };
        let mut score = |p: V3| {
            let far = from.map_or(0.0, |f| math::remap_clamped(math::distance(p, f), 0.0, self.search_radius, 0.0, 1.0));
            let wall = closest_edge(p).is_some_and(|edge| math::distance(edge, p) < 1.5);
            if wall { far + 2.0 } else { far }
        };
        let mut scored: Vec<(V3, f32)> = points.into_iter().map(|p| (p, score(p))).collect();
        sort_by_score_desc(&mut scored);
        scored
    }

    fn hides_at(&self, env: &mut impl TargetEnv, spot: V3, lkp: V3) -> bool {
        let world = env.nav_to_world(spot);
        if !env.in_zone(world) || env.in_water(world) || env.can_be_seen_at_from(math::add(world, HIDDEN_HEIGHT), lkp) {
            return false;
        }
        let Some(path) = env.calculate_path(spot).filter(|p| p.complete) else { return false };
        (0.5..=self.search_radius * 3.0).contains(&path.length())
    }

    fn hide_at_cover_point(&mut self, env: &mut impl TargetEnv, lkp: V3) -> bool {
        let Some((point, at)) = env.best_cover_point(lkp, self.search_radius) else { return false };
        if !env.in_zone(at) {
            return false;
        }
        let spot = env.world_to_nav(at);
        if !env.set_destination(spot, true, self.speed) {
            return false;
        }
        env.hold_cover(point);
        self.held_cover = Some(point);
        true
    }

    /// port: Rust.Ai.Gen2.State_MoveToCoverHiddenFromTarget.OnStateUpdate
    pub fn update(&mut self, env: &mut impl TargetEnv, dt: f32) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToCoverHiddenFromTarget.OnStateUpdate");
        if !env.has_path() {
            return Status::SUCCESS;
        }
        if let Some(left) = &mut self.remaining_walk {
            *left -= f64::from(dt);
            if *left <= 0.0 {
                self.remaining_walk = None;
                env.set_gait(SPRINT);
            }
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_MoveToCoverHiddenFromTarget.OnStateExit
    pub fn exit(&mut self, env: &mut impl TargetEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToCoverHiddenFromTarget.OnStateExit");
        if let Some(point) = self.held_cover.take() {
            env.release_cover(point);
        }
        self.remaining_walk = None;
        env.reset_path();
    }
}
