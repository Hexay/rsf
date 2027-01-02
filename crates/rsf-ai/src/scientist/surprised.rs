//! `State_ScientistSurprised`: a guard that just became aware of its target stops, turns to it
//! backing off, and fires a short inaccurate burst once it faces it.

use super::Voiceline;
use super::target::TargetEnv;
use crate::fsm::Status;
use crate::math::{self, V3};
use rsf_unity::arr::angle;

/// The backward walk while turning, m/s.
const BACK_OFF: f32 = 1.7;

#[derive(Debug, Clone, PartialEq)]
pub struct Surprised {
    pub angular_speed_override: f32,
    pub time_before_turning: f32,
    pub min_time_before_shooting: f32,
    pub shooting_duration: f32,
    pub max_duration: f32,
    pub voiceline: Voiceline,
    pub elapsed: f32,
    pub elapsed_shooting: f32,
    pub from_behind: bool,
    pub previous_angular_speed: f32,
}

impl Default for Surprised {
    fn default() -> Self {
        Self {
            angular_speed_override: 0.0,
            time_before_turning: 0.0,
            min_time_before_shooting: 0.6,
            shooting_duration: 0.4,
            max_duration: 1.0,
            voiceline: Voiceline::Surprise,
            elapsed: 0.0,
            elapsed_shooting: 0.0,
            from_behind: false,
            previous_angular_speed: 0.0,
        }
    }
}

/// `Vector3.Angle(Owner.transform.forward, (lkp - Owner.transform.position).WithY(0))`.
fn off_target(env: &mut impl TargetEnv, lkp: V3) -> f32 {
    let to = math::sub(lkp, env.owner_position());
    angle(env.forward(), [to[0], 0.0, to[2]])
}

impl Surprised {
    /// port: Rust.Ai.Gen2.State_ScientistSurprised.OnStateEnter
    pub fn enter(&mut self, env: &mut impl TargetEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ScientistSurprised.OnStateEnter");
        let Some(lkp) = env.target_lkp(false, false, true) else { return Status::FAILURE };
        let forward = env.forward();
        env.set_override_direction(Some(math::normalize_xz(forward)));
        env.pause_agent();
        env.set_shooting(false, false);
        env.bark(self.voiceline);
        self.elapsed = 0.0;
        self.elapsed_shooting = 0.0;
        if self.angular_speed_override > 0.0 {
            self.previous_angular_speed = env.angular_speed();
            env.set_angular_speed(self.angular_speed_override);
        }
        self.from_behind = off_target(env, lkp) > 60.0;
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_ScientistSurprised.OnStateUpdate
    pub fn update(&mut self, env: &mut impl TargetEnv, dt: f32) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ScientistSurprised.OnStateUpdate");
        let Some(lkp) = env.target_lkp(true, false, false) else { return Status::FAILURE };
        self.elapsed += dt;
        if !self.from_behind || self.elapsed >= self.time_before_turning {
            let to = math::sub(lkp, env.eye_position());
            env.set_override_direction(Some(to));
            let back = math::normalize_xz(env.world_to_nav_dir(to));
            env.move_agent(math::scale(back, -dt * BACK_OFF));
        }
        if self.elapsed >= self.min_time_before_shooting && off_target(env, lkp) <= 5.0 {
            env.allow_shooting(true);
        }
        if env.shooting_allowed() {
            self.elapsed_shooting += dt;
            if self.elapsed_shooting >= self.shooting_duration {
                return Status::SUCCESS;
            }
        }
        if self.elapsed > self.max_duration { Status::SUCCESS } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.State_ScientistSurprised.OnStateExit
    pub fn exit(&mut self, env: &mut impl TargetEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.State_ScientistSurprised.OnStateExit");
        if self.angular_speed_override > 0.0 {
            env.set_angular_speed(self.previous_angular_speed);
        }
        env.set_override_direction(None);
        env.unpause_agent();
        env.set_shooting(true, true);
    }
}
