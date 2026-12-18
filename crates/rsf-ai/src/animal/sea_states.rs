//! `JellyfishFSM.State_Drift` and `SeaTurtleFSM.State_Flee` (a [`SwimToPoint`]), with their
//! serialized fields from the class's `InitShared` record.

use super::swimming_fsm::{RoamWater, SwimFsmEnv};
use super::water::can_swim_at;
use crate::fsm::Status;
use crate::life::record::{Rec, f32_hex};
use crate::math::{self, V3};
use crate::timer::{TimeSince, TimeUntil};

/// `State_Drift`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drift {
    pub duration_range: [f32; 2],
    pub end: TimeUntil,
}

impl Drift {
    /// port: Rust.Ai.Gen2.JellyfishFSM+State_Drift.OnStateEnter
    pub fn enter(&mut self, env: &mut impl SwimFsmEnv) -> Status {
        let p = env.position();
        env.set_destination(p);
        let now = env.time();
        let d = env.draw_range("State_Drift.OnStateEnter", self.duration_range[0], self.duration_range[1]);
        self.end.set(now, d);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.JellyfishFSM+State_Drift.OnStateUpdate
    pub fn update(&mut self, env: &mut impl SwimFsmEnv) -> Status {
        if self.end.get(env.time()) <= 0.0 { Status::SUCCESS } else { Status::NONE }
    }
}

/// What `SeaTurtleFSM.State_Flee` reads beyond [`SwimFsmEnv`].
pub trait TurtleEnv: SwimFsmEnv {
    /// `Senses.FindTargetPosition`.
    fn flee_target_position(&mut self) -> Option<V3>;
    /// `Blackboard.Remove(key)`.
    fn blackboard_remove(&mut self, key: &'static str);
    /// `SeaTurtle.IsFleeing()` (`Flags.Reserved8`).
    fn is_fleeing(&mut self) -> bool;
    /// `SeaTurtle.SetFleeing(toggle)`.
    fn set_fleeing(&mut self, on: bool);
    fn forward(&mut self) -> V3;
    fn right(&mut self) -> V3;
}

/// `SeaTurtleFSM.State_Flee`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurtleFlee {
    pub desired_distance: f32,
    pub distance: f32,
    pub max_attempts: i32,
    pub flee_duration: f32,
    pub dive_bias: f32,
    pub flee_retreat_steps: i32,
    pub attempts: i32,
    pub start_distance: f32,
    pub since_flee_started: TimeSince,
}

impl Default for TurtleFlee {
    fn default() -> Self {
        Self {
            desired_distance: 50.0,
            distance: 20.0,
            max_attempts: 3,
            flee_duration: 5.0,
            dive_bias: 0.5,
            flee_retreat_steps: 4,
            attempts: 0,
            start_distance: 0.0,
            since_flee_started: TimeSince::default(),
        }
    }
}

impl TurtleFlee {
    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.OnStateEnter
    pub fn enter(&mut self, env: &mut impl TurtleEnv) -> Status {
        env.blackboard_remove("HitByFire");
        let Some(target) = env.flee_target_position() else { return Status::SUCCESS };
        self.attempts = 0;
        let now = env.time();
        self.since_flee_started.set(now, 0.0);
        self.start_distance = math::distance(env.position(), target);
        self.set_destination(env)
    }

    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.OnStateUpdate
    pub fn update(&mut self, env: &mut impl TurtleEnv) -> Status {
        let target = env.flee_target_position();
        if let Some(t) = target
            && math::distance(t, env.position()) > self.desired_distance + self.start_distance
        {
            return Status::SUCCESS;
        }
        let now = env.time();
        if self.since_flee_started.get(now) <= self.flee_duration {
            return Status::NONE;
        }
        if target.is_none() {
            return Status::SUCCESS;
        }
        self.attempts += 1;
        self.since_flee_started.set(now, 0.0);
        if self.attempts >= self.max_attempts {
            return Status::SUCCESS;
        }
        self.set_destination(env)
    }

    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.GetFleeDirection
    pub fn flee_direction(&self, env: &mut impl TurtleEnv, pos: V3, target: V3) -> V3 {
        let mut v = math::normalize_xz_2d(math::sub(pos, target));
        if math::sqr_magnitude(v) < 0.001 {
            v = math::normalize_xz_2d(env.forward());
        }
        if math::sqr_magnitude(v) < 0.001 {
            v = math::normalize_xz_2d(env.right());
        }
        math::normalized(math::add(v, math::scale([0.0, -1.0, 0.0], self.dive_bias)))
    }

    fn set_destination(&mut self, env: &mut impl TurtleEnv) -> Status {
        let (ok, d) = self.pick(env);
        if !ok {
            return Status::SUCCESS;
        }
        let c = env.water_clamp(d);
        env.set_destination(c);
        self.set_urgent(env, true);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.TryPickDestination
    fn pick(&mut self, env: &mut impl TurtleEnv) -> (bool, V3) {
        let Some(target) = env.flee_target_position() else { return (false, [0.0; 3]) };
        let position = env.position();
        let dir = self.flee_direction(env, position, target);
        let dest = math::add(position, math::scale(dir, self.distance));
        if can_swim_at(env, dest) {
            return (true, dest);
        }
        for n in (1..self.flee_retreat_steps).rev() {
            let v = math::add(position, math::scale(dir, self.distance * n as f32 / self.flee_retreat_steps as f32));
            if can_swim_at(env, v) {
                return (true, v);
            }
        }
        (true, position)
    }

    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.SetUrgent
    pub fn set_urgent(&mut self, env: &mut impl TurtleEnv, urgent: bool) {
        if env.is_fleeing() != urgent {
            env.set_fleeing(urgent);
        }
    }

    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+State_SwimToPoint.OnStateExit (Flee's)
    pub fn exit(&mut self, env: &mut impl TurtleEnv) {
        self.set_urgent(env, false);
        let p = env.position();
        env.set_destination(p);
    }
}

fn pre_f(r: &Rec, k: &str, d: f32) -> f32 {
    r.pre_f32(k).unwrap_or(d)
}

fn pre_i(r: &Rec, k: &str, d: i32) -> i32 {
    r.pre.get(k).and_then(serde_json::Value::as_i64).map_or(d, |v| v as i32)
}

fn pre_pair(r: &Rec, k: &str, d: [f32; 2]) -> [f32; 2] {
    let a = r.pre.get(k).and_then(serde_json::Value::as_array);
    let at = |i: usize| a.and_then(|a| f32_hex(a.get(i)?)).unwrap_or(d[i]);
    [at(0), at(1)]
}

/// `State_Drift` from its record (`driftDurationRange`; code default 4..12).
pub fn drift(r: &Rec) -> Drift {
    Drift { duration_range: pre_pair(r, "driftDurationRange", [4.0, 12.0]), end: TimeUntil::default() }
}

/// `State_RoamWater` from its record.
pub fn roam_water(r: &Rec) -> RoamWater {
    let d = RoamWater::default();
    RoamWater {
        distance_range: pre_pair(r, "distanceRange", d.distance_range),
        home_radius: pre_f(r, "homeRadius", d.home_radius),
        arrive_distance: pre_f(r, "arriveDistance", d.arrive_distance),
        min_water_depth: pre_f(r, "minWaterDepth", d.min_water_depth),
        target_depth_fraction: pre_f(r, "targetDepthFraction", d.target_depth_fraction),
        depth_jitter_fraction: pre_f(r, "depthJitterFraction", d.depth_jitter_fraction),
        max_attempts: pre_i(r, "maxAttempts", d.max_attempts),
        leg_timeout: pre_f(r, "legTimeout", d.leg_timeout),
        ..d
    }
}

/// `SeaTurtleFSM.State_Flee` from its record.
pub fn turtle_flee(r: &Rec) -> TurtleFlee {
    let d = TurtleFlee::default();
    TurtleFlee {
        desired_distance: pre_f(r, "desiredDistance", d.desired_distance),
        distance: pre_f(r, "distance", d.distance),
        max_attempts: pre_i(r, "maxAttempts", d.max_attempts),
        flee_duration: pre_f(r, "fleeDuration", d.flee_duration),
        dive_bias: pre_f(r, "diveBias", d.dive_bias),
        flee_retreat_steps: pre_i(r, "fleeRetreatSteps", d.flee_retreat_steps),
        ..d
    }
}
