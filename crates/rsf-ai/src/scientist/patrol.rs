//! The no-target bodies: `State_Patrol`, `State_PatrolIdle`, `State_ScientistDead`'s effect, over
//! [`ScientistEnv`] (Eqs sampling plus what a humanoid's patrol reads).

use crate::agent::NavPath;
use crate::animal::env::Gait;
use crate::animal::eqs::{EqsEnv, sample_navigable, sort_by_score_desc};
use crate::fsm::Status;
use crate::math::{self, V3};

pub trait ScientistEnv: EqsEnv {
    /// `Random.value`.
    fn draw_value(&mut self, site: &'static str) -> f32;
    /// `Agent.nextPosition`.
    fn nav_position(&mut self) -> V3;
    /// `Agent.SamplePosition(p, out hit, max)` (nav space).
    fn sample_position(&mut self, p: V3, max_distance: f32) -> Option<V3>;
    /// `Agent.IsInWater` (world space).
    fn in_water(&mut self, p: V3) -> bool;
    fn has_path(&mut self) -> bool;
    fn reset_path(&mut self);
    fn gait_speed(&mut self, gait: Gait) -> f32;
    /// `Owner.transform.forward`.
    fn forward(&mut self) -> V3;
    /// `State_Patrol.Reset`: `Senses.ClearTarget`, `Blackboard.Clear`, and full health when hurt
    /// but not attacked for 120 s.
    fn patrol_reset(&mut self);
    /// `ClientAnim.IsRelaxed = relaxed`, `IsAiming = !relaxed`, `Shooting.AllowShooting = !relaxed`.
    fn set_relaxed(&mut self, relaxed: bool);
    /// `Agent.overrideDirectionWS`.
    fn override_direction(&mut self) -> Option<V3>;
    fn set_override_direction(&mut self, d: Option<V3>);
    fn remaining_distance(&mut self) -> f32;
    /// `NpcZoneComponent.IsPointInsideZone` (world space).
    fn in_zone(&mut self, p: V3) -> bool;
    /// `Agent.CalculatePath(dst, path)` (nav space).
    fn calculate_path(&mut self, dst: V3) -> Option<NavPath>;
    /// `Agent.SetPath(path)`.
    fn set_path(&mut self, path: NavPath) -> bool;
    /// `Agent.speed = v`.
    fn set_agent_speed(&mut self, v: f32);
    /// `Agent.lastValidPath`.
    fn last_valid_path(&mut self) -> Vec<V3>;
    fn nav_to_world(&mut self, p: V3) -> V3;
    fn nav_to_world_dir(&mut self, d: V3) -> V3;
    /// `Senses.Trace(origin + EyeOffset, dir, …, 1218519041)`: the hit normal.
    fn eye_trace(&mut self, origin: V3, dir: V3) -> Option<V3>;
    /// `Effect.server.Run(DeathEffect, position, up)`.
    fn death_effect(&mut self);
}

#[derive(Debug, Clone, PartialEq)]
pub struct Patrol {
    pub distance: [f32; 2],
    pub home_radius: f32,
    pub speed: Gait,
    pub spawn: Option<V3>,
    pub end_direction: Option<V3>,
}

impl Default for Patrol {
    fn default() -> Self {
        Self { distance: [4.0, 6.0], home_radius: 10.0, speed: 0, spawn: None, end_direction: None }
    }
}

const SITE: &str = "State_Patrol.TrySetPatrolDestination";

impl Patrol {
    /// port: Rust.Ai.Gen2.State_Patrol.OnStateEnter
    pub fn enter(&mut self, env: &mut impl ScientistEnv) -> Status {
        env.patrol_reset();
        if self.spawn.is_none() {
            self.spawn = Some(env.nav_position());
        }
        if !self.try_set_destination(env) {
            return Status::FAILURE;
        }
        env.set_relaxed(true);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_Patrol.TrySetPatrolDestination
    fn try_set_destination(&mut self, env: &mut impl ScientistEnv) -> bool {
        let next = env.nav_position();
        let home = self.spawn.unwrap_or(next);
        let away = math::distance(home, next) > self.home_radius;
        let dist = env.draw_range(SITE, self.distance[0], self.distance[1]);
        let (points, connected) = sample_navigable(env, next, dist, dist, 8);
        let to_home = math::normalized(math::sub(home, next));
        let mut scored: Vec<(V3, f32)> = Vec::with_capacity(points.len());
        for p in points {
            let s = if away {
                math::remap_clamped(math::dot(to_home, math::normalize_xz(math::sub(p, next))), -1.0, 1.0, 0.0, 1.0)
            } else {
                env.draw_value(SITE)
            };
            scored.push((p, s));
        }
        sort_by_score_desc(&mut scored);
        for (p, _) in scored {
            let dest = if connected {
                p
            } else {
                match env.sample_position(p, 3.5) {
                    Some(h) => h,
                    None => continue,
                }
            };
            let w = env.nav_to_world(dest);
            if !env.in_zone(w) || env.in_water(w) {
                continue;
            }
            let Some(path) = env.calculate_path(dest) else { continue };
            if !path.complete {
                let end = env.nav_to_world(path.destination());
                if !env.in_zone(end) || env.in_water(end) {
                    continue;
                }
            }
            env.set_path(path);
            let v = env.gait_speed(self.speed);
            env.set_agent_speed(v);
            let corners = env.last_valid_path();
            if let [.., a, b] = corners[..] {
                let d = math::normalize_xz(math::sub(b, a));
                let dir = env.nav_to_world_dir([d[0] * 3.0, d[1] * 3.0, d[2] * 3.0]);
                let end = env.nav_to_world(b);
                if let Some(n) = env.eye_trace(end, dir) {
                    self.end_direction = Some([n[0], 0.0, n[2]]);
                }
            }
            return true;
        }
        false
    }

    /// port: Rust.Ai.Gen2.State_Patrol.OnStateUpdate
    pub fn update(&mut self, env: &mut impl ScientistEnv) -> Status {
        if !env.has_path() {
            return Status::SUCCESS;
        }
        if let Some(d) = self.end_direction
            && env.override_direction().is_none()
            && env.remaining_distance() < 2.5
        {
            env.set_override_direction(Some(d));
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_Patrol.OnStateExit
    pub fn exit(&mut self, env: &mut impl ScientistEnv) {
        env.set_relaxed(false);
        self.end_direction = None;
        env.set_override_direction(None);
        env.reset_path();
    }
}

/// port: Rust.Ai.Gen2.State_PatrolIdle.OnStateEnter
pub fn idle_enter(env: &mut impl ScientistEnv) -> Status {
    env.set_relaxed(true);
    let f = env.forward();
    env.set_override_direction(Some(f));
    Status::NONE
}

/// port: Rust.Ai.Gen2.State_PatrolIdle.OnStateExit
pub fn idle_exit(env: &mut impl ScientistEnv) {
    env.set_relaxed(false);
    env.set_override_direction(None);
}
