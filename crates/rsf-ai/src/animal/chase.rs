//! The target-relative movers: `State_MoveToTarget` (with `State_AnimalChase`'s overrides, also
//! `State_AnimalBite`'s base) and `State_Flee`.

use super::env::{AnimalEnv, Gait, WaterAvoidance};
use super::eqs::{sample_navigable, sort_by_score_desc};
use crate::agent::{DestParams, rotation};
use crate::fsm::Status;
use crate::math::{self, V3};

/// `State_MoveToTarget`.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveToTarget {
    pub gait: Gait,
    pub succeed_at_destination: bool,
    pub stop_at_destination: bool,
    pub acceleration: f32,
    pub deceleration: f32,
    pub stopping_distance: f32,
    /// `State_AnimalChase.offNavmeshSampleRadius`; None = a plain `State_MoveToTarget`.
    pub off_navmesh_radius: Option<f32>,
}

impl Default for MoveToTarget {
    fn default() -> Self {
        Self {
            gait: 5,
            succeed_at_destination: true,
            stop_at_destination: true,
            acceleration: 0.0,
            deceleration: 0.0,
            stopping_distance: 0.0,
            off_navmesh_radius: Some(6.0),
        }
    }
}

/// `State_Flee`.
#[derive(Debug, Clone, PartialEq)]
pub struct Flee {
    pub desired_distance: f32,
    pub distance: f32,
    pub gait: Gait,
    pub max_attempts: i32,
    pub water: WaterAvoidance,
    pub clear_target_on_exit: bool,
    pub attempts: i32,
    pub start_distance: f32,
}

impl Default for Flee {
    fn default() -> Self {
        Self {
            desired_distance: 50.0,
            distance: 20.0,
            gait: 4,
            max_attempts: 3,
            water: WaterAvoidance::None,
            clear_target_on_exit: false,
            attempts: 0,
            start_distance: 0.0,
        }
    }
}

/// port: Rust.Ai.Gen2.State_Flee.GetFleeDirection
pub fn flee_direction(pos: V3, target: V3) -> V3 {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Flee.GetFleeDirection");
    math::normalize_xz(math::sub(pos, target))
}

fn over(x: f32) -> Option<f32> {
    (x > 0.0).then_some(x)
}

impl MoveToTarget {
    /// The FSMs here enter it without a payload entity (no `TrySetTarget`).
    pub fn enter(&mut self, env: &mut impl AnimalEnv) -> Status {
        self.enter_to(env, |e| self.destination(e))
    }

    /// port: Rust.Ai.Gen2.State_MoveToTarget.OnStateEnter
    /// After the payload's `TrySetTarget` (the caller's); `dest` = the `GetMoveDestination` override.
    pub fn enter_to<E: AnimalEnv>(&self, env: &mut E, mut dest: impl FnMut(&mut E) -> Option<V3>) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToTarget.OnStateEnter");
        env.reset_path();
        match dest(env) {
            Some(d) if self.move_to(env, d) => Status::NONE,
            _ => Status::FAILURE,
        }
    }

    /// port: Rust.Ai.Gen2.State_AnimalChase.OnStateUpdate
    pub fn update(&mut self, env: &mut impl AnimalEnv, dt: f32) -> Status {
        if self.off_navmesh_radius.is_some()
            && !env.has_path()
            && let Some(t) = env.find_target_position()
        {
            let forward = math::normalize_xz(math::sub(t, env.position()));
            if math::dot(forward, forward) > 0.001 {
                let max = (f64::from(env.angular_speed()) * f64::from(dt)) as f32;
                let q = rotation::rotate_towards_mono(env.rotation(), rotation::look_rotation_native(forward), max);
                env.set_rotation(rotation::store_rotation(q));
            }
        }
        self.update_to(env, |e| self.destination(e))
    }

    /// port: Rust.Ai.Gen2.State_MoveToTarget.OnStateUpdate
    pub fn update_to<E: AnimalEnv>(&self, env: &mut E, mut dest: impl FnMut(&mut E) -> Option<V3>) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToTarget.OnStateUpdate");
        if !env.has_path() && self.succeed_at_destination {
            return Status::SUCCESS;
        }
        match dest(env) {
            Some(d) if self.move_to(env, d) => Status::NONE,
            _ => Status::FAILURE,
        }
    }

    /// port: Rust.Ai.Gen2.State_MoveToTarget.OnStateExit
    pub fn exit(&self, env: &mut impl AnimalEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToTarget.OnStateExit");
        env.reset_path();
    }

    /// port: Rust.Ai.Gen2.State_MoveToTarget.Move
    pub fn move_to(&self, env: &mut impl AnimalEnv, d: V3) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_MoveToTarget.Move");
        let p = DestParams {
            gait: Some(self.gait),
            acceleration: over(self.acceleration),
            deceleration: over(self.deceleration),
            stopping: over(self.stopping_distance),
            deviation: None,
            swim_depth: None,
        };
        env.set_destination(d, self.stop_at_destination, p)
    }

    /// port: Rust.Ai.Gen2.State_AnimalChase.GetMoveDestination
    fn destination(&self, env: &mut impl AnimalEnv) -> Option<V3> {
        let t = env.find_target_position()?;
        let Some(r) = self.off_navmesh_radius else { return Some(t) };
        Some(env.sample_position(t, 0.5).or_else(|| env.sample_position(t, r)).unwrap_or(t))
    }
}

impl Flee {
    /// `Blackboard.Remove("HitByFire")`: nothing here reads the blackboard.
    pub fn enter(&mut self, env: &mut impl AnimalEnv) -> Status {
        self.enter_with(env, Self::move_away)
    }

    /// port: Rust.Ai.Gen2.State_Flee.OnStateEnter
    /// After `Blackboard.Remove("HitByFire")` (the caller's); `mv` = the `MoveAwayFromTarget` override.
    pub fn enter_with<E: AnimalEnv>(&mut self, env: &mut E, mv: impl FnOnce(&mut Self, &mut E) -> Status) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Flee.OnStateEnter");
        let Some(t) = env.find_target_position() else { return Status::SUCCESS };
        self.attempts = 0;
        self.start_distance = math::distance(env.position(), t);
        mv(self, env)
    }

    pub fn update(&mut self, env: &mut impl AnimalEnv) -> Status {
        self.update_with(env, Self::move_away)
    }

    /// port: Rust.Ai.Gen2.State_Flee.OnStateUpdate
    pub fn update_with<E: AnimalEnv>(&mut self, env: &mut E, mv: impl FnOnce(&mut Self, &mut E) -> Status) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Flee.OnStateUpdate");
        let t = env.find_target_position();
        // Mono keeps the unstored sum in double
        let w = f64::from;
        if let Some(t) = t
            && w(math::distance(t, env.position())) > w(self.desired_distance) + w(self.start_distance)
        {
            return Status::SUCCESS;
        }
        if env.has_path() {
            return Status::NONE;
        }
        if t.is_none() {
            return Status::SUCCESS;
        }
        self.attempts += 1;
        if self.attempts >= self.max_attempts {
            return Status::SUCCESS;
        }
        mv(self, env)
    }

    /// port: Rust.Ai.Gen2.State_Flee.OnStateExit
    pub fn exit(&mut self, env: &mut impl AnimalEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Flee.OnStateExit");
        env.reset_path();
        if self.clear_target_on_exit {
            env.clear_target();
        }
    }

    /// port: Rust.Ai.Gen2.State_Flee.MoveAwayFromTarget
    pub fn move_away(&mut self, env: &mut impl AnimalEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_Flee.MoveAwayFromTarget");
        let Some(t) = env.find_target_position() else { return Status::SUCCESS };
        let next = env.nav_position();
        let (points, connected) = sample_navigable(env, next, self.distance, self.distance, 8);
        let away = flee_direction(next, t);
        let mut scored: Vec<(V3, f32)> = Vec::with_capacity(points.len());
        for p in points {
            let mut s = math::dot(away, math::normalize_xz(math::sub(p, next)));
            if self.water != WaterAvoidance::None && env.water_depth(p) > 0.01 {
                match self.water {
                    WaterAvoidance::Prefer => s += 0.5,
                    WaterAvoidance::Avoid => s -= 1.0,
                    _ => continue,
                }
            }
            scored.push((p, s));
        }
        sort_by_score_desc(&mut scored);
        for (p, _) in scored {
            let dest = if connected {
                p
            } else {
                match env.sample_position(p, 10.0) {
                    Some(h) => h,
                    None => continue,
                }
            };
            let d = DestParams { gait: Some(self.gait), ..Default::default() };
            if (env.can_swim() || !env.in_water(dest)) && env.set_destination(dest, false, d) {
                return Status::NONE;
            }
        }
        Status::FAILURE
    }
}
