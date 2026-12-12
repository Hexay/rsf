//! `LivestockAnimalFSM`'s `State_Follow` and its `State_CuriousFollow`: keep up with a player,
//! side by side with the herd's other walkers. `base.*` of a plain `FSMStateBase` is `None`.

use super::geo::{gait, normalize_xz};
use super::{LivestockFsmEnv, Mind, time};
use crate::agent::DestParams;
use crate::animal::env::Gait;
use crate::fsm::Status;
use crate::math::{self, V3};
use crate::timer::TimeUntil;

const ARRIVED_DISTANCE: f32 = 1.0;
/// `State_Follow.StandingSpeed`.
const STANDING_SPEED: f32 = 0.5;
const LANE_SEARCH_INTERVAL: f32 = 0.5;

/// `State_Follow`; its target is the caller's `GetTarget`.
#[derive(Debug, Clone, PartialEq)]
pub struct Follow {
    pub min_speed: Gait,
    pub max_speed: Gait,
    pub ideal_distance: f32,
    pub lane_width: f32,
    pub lane_offset: f32,
    pub next_lane_search: TimeUntil,
}

impl Default for Follow {
    fn default() -> Self {
        Self { min_speed: gait::SNEAK, max_speed: gait::SPRINT, ideal_distance: 3.0, lane_width: 1.5, lane_offset: 0.0, next_lane_search: TimeUntil::default() }
    }
}

impl Follow {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Follow.OnStateEnter
    pub fn enter(&mut self, env: &mut impl LivestockFsmEnv, target: Option<u64>) -> Status {
        self.next_lane_search.set(time(env), 0.0);
        if !self.keep_up(env, target) {
            return Status::FAILURE;
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Follow.OnStateUpdate
    pub fn update(&mut self, env: &mut impl LivestockFsmEnv, target: Option<u64>) -> Status {
        if !self.keep_up(env, target) {
            return Status::FAILURE;
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Follow.KeepUp
    fn keep_up(&mut self, env: &mut impl LivestockFsmEnv, target: Option<u64>) -> bool {
        let Some(t) = target else { return true };
        let position = env.entity_position(t);
        let lane = self.lane_position(env, t, position);
        if !self.keep_up_with(env, t, lane) {
            if !math::approx_eq(lane, position) {
                return self.keep_up_with(env, t, position);
            }
            return false;
        }
        true
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Follow.LanePosition
    fn lane_position(&mut self, env: &mut impl LivestockFsmEnv, target: u64, position: V3) -> V3 {
        let now = time(env);
        if self.next_lane_search.get(now) <= 0.0 {
            self.next_lane_search.set(now, LANE_SEARCH_INTERVAL);
            let (left, right) = env.count_walking_abreast(target);
            self.lane_offset = (left - right) as f32 * 0.5 * self.lane_width;
        }
        let rhs = normalize_xz(math::sub(position, env.position()));
        let v = math::add(position, math::scale(math::cross([0.0, 1.0, 0.0], rhs), self.lane_offset));
        if self.lane_offset != 0.0 {
            let (from, to) = (env.world_to_nav(position), env.world_to_nav(v));
            if let Some(hit) = env.agent_raycast(from, to) {
                return env.nav_to_world(hit);
            }
        }
        v
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Follow.KeepUpWith
    fn keep_up_with(&self, env: &mut impl LivestockFsmEnv, target: u64, position: V3) -> bool {
        let num = math::distance(env.position(), position);
        let speed = env.estimated_speed_2d(target);
        if num <= ARRIVED_DISTANCE {
            return true;
        }
        if speed < STANDING_SPEED {
            if num > self.ideal_distance {
                return env.set_destination(position, true, DestParams { gait: Some(self.max_speed), stopping: Some(self.ideal_distance), ..Default::default() });
            }
            if env.has_path() {
                let deceleration = env.agent_emergency_deceleration();
                return env.set_destination(position, true, DestParams { gait: Some(self.min_speed), deceleration: Some(deceleration), ..Default::default() });
            }
            return true;
        }
        let g = if num > self.ideal_distance { self.max_speed } else { self.closest_gait(env, speed * num / self.ideal_distance) };
        env.set_destination(position, false, DestParams { gait: Some(g), ..Default::default() })
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Follow.ClosestGait
    fn closest_gait(&self, env: &mut impl LivestockFsmEnv, speed: f32) -> Gait {
        let (mut result, mut best) = (self.min_speed, f32::MAX);
        for g in self.min_speed..=self.max_speed {
            let d = (env.agent_penalised_gait_speed(g) - speed).abs();
            if d < best {
                result = g;
                best = d;
            }
        }
        result
    }
}

/// `State_CuriousFollow`: [`Follow`] after `CuriousAbout`.
#[derive(Debug, Clone, PartialEq)]
pub struct CuriousFollow {
    pub follow: Follow,
    pub retry_delay: f32,
    pub walk_failed: bool,
}

impl Default for CuriousFollow {
    fn default() -> Self {
        Self { follow: Follow { min_speed: gait::SNEAK, max_speed: gait::WALK, ..Follow::default() }, retry_delay: 15.0, walk_failed: false }
    }
}

impl CuriousFollow {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_CuriousFollow.GetTarget
    pub fn target(env: &mut impl LivestockFsmEnv) -> Option<u64> {
        env.curious_about()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_CuriousFollow.OnStateEnter
    pub fn enter(&mut self, env: &mut impl LivestockFsmEnv) -> Status {
        self.walk_failed = false;
        if env.start_curious_follow().is_none() {
            return self.record(Status::FAILURE);
        }
        let t = Self::target(env);
        let s = self.follow.enter(env, t);
        self.record(s)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_CuriousFollow.OnStateUpdate
    pub fn update(&mut self, env: &mut impl LivestockFsmEnv) -> Status {
        let t = Self::target(env);
        let s = self.follow.update(env, t);
        self.record(s)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_CuriousFollow.OnStateExit
    pub fn exit(&mut self, env: &mut impl LivestockFsmEnv, mind: &mut Mind) {
        env.stop_curious_follow();
        if self.walk_failed {
            mind.next_curious_follow.set(time(env), self.retry_delay);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_CuriousFollow.Record
    fn record(&mut self, status: Status) -> Status {
        self.walk_failed = status == Status::FAILURE;
        status
    }
}
