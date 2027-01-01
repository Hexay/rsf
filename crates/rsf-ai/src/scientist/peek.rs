//! `State_MoveToPointWithLosOnTarget` (PopOut): out of cover, walking to a spot it can shoot its
//! target's last known position from, another one than last time.

use super::target::TargetEnv;
use crate::animal::env::Gait;
use crate::animal::eqs::{sample_navigable, sort_by_score_desc};
use crate::fsm::Status;
use crate::math::{self, V3};

/// `RustNavMeshAgent.Speeds.Walk`.
const WALK: Gait = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Peek {
    pub search_radius: f32,
    /// `lastChosenPeekNS`, kept over entries.
    pub last_spot: Option<V3>,
}

impl Default for Peek {
    fn default() -> Self {
        Self { search_radius: 8.0, last_spot: None }
    }
}

impl Peek {
    /// port: Rust.Ai.Gen2.State_MoveToPointWithLosOnTarget.OnStateEnter
    pub fn enter(&mut self, env: &mut impl TargetEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToPointWithLosOnTarget.OnStateEnter");
        let Some(target) = env.find_target() else { return Status::FAILURE };
        let Some(lkp) = env.target_lkp(true, false, true) else { return Status::FAILURE };
        let fresh = env.in_zone(lkp) || env.visibility_status(target).is_some_and(|s| s.time_not_visible < 30.0);
        let (inner, count) = if fresh { (self.search_radius * 0.5, 16) } else { (self.search_radius, 4) };
        let next = env.nav_position();
        let (points, connected) = sample_navigable(env, next, self.search_radius, inner, count);
        for (p, _) in self.ranked(points) {
            let Some(spot) = (if connected { Some(p) } else { env.sample_position(p, 3.5) }) else { continue };
            if self.sees_from(env, spot, lkp) && env.set_destination(spot, true, WALK) {
                self.last_spot = Some(spot);
                return Status::NONE;
            }
        }
        Status::FAILURE
    }

    /// The sampled points, the furthest from the last spot first.
    pub fn ranked(&self, points: Vec<V3>) -> Vec<(V3, f32)> {
        let score = |p: V3| self.last_spot.map_or(0.0, |l| math::remap_clamped(math::distance(p, l), 0.0, self.search_radius, 0.0, 1.0));
        let mut scored: Vec<(V3, f32)> = points.into_iter().map(|p| (p, score(p))).collect();
        sort_by_score_desc(&mut scored);
        scored
    }

    pub fn is_last_spot(&self, spot: V3) -> bool {
        self.last_spot.is_some_and(|l| math::distance(spot, l) < 2.0)
    }

    fn sees_from(&self, env: &mut impl TargetEnv, spot: V3, lkp: V3) -> bool {
        let world = env.nav_to_world(spot);
        if !env.in_zone(world) || self.is_last_spot(spot) || env.in_water(world) {
            return false;
        }
        let eye_offset = math::sub(env.eye_position(), env.owner_position());
        env.can_shoot_from_at(math::add(world, eye_offset), lkp)
            && env.calculate_path(spot).is_some_and(|p| p.complete && p.length() <= self.search_radius * 3.0)
    }

    /// port: Rust.Ai.Gen2.State_MoveToPointWithLosOnTarget.OnStateUpdate
    pub fn update(env: &mut impl TargetEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToPointWithLosOnTarget.OnStateUpdate");
        if env.has_path() { Status::NONE } else { Status::SUCCESS }
    }

    /// port: Rust.Ai.Gen2.State_MoveToPointWithLosOnTarget.OnStateExit
    pub fn exit(env: &mut impl TargetEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToPointWithLosOnTarget.OnStateExit");
        env.reset_path();
    }
}
