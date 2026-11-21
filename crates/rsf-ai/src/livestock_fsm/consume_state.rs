//! `State_ConsumeAtLocation` (walk to the spot [`super::consume`] found, then eat or drink) and
//! its `State_Graze` / `State_Drink` overrides.

use super::geo::gait;
use super::{LivestockFsmEnv, Mind, move_with_ramped_speed, time};
use crate::animal::env::Gait;
use crate::fsm::Status;
use crate::timer::TimeUntil;

/// `State_ConsumeAtLocation`'s subclass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Consumes {
    Graze,
    Drink,
}

/// `State_ConsumeAtLocation`; `consuming` = its `Phase.Consuming`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsumeAtLocation {
    pub kind: Consumes,
    pub distance_range: [f32; 2],
    pub max_speed: Gait,
    pub duration_range: [f32; 2],
    pub post_animation_duration: f32,
    pub min_speed: Gait,
    pub consuming: bool,
    pub end_time: TimeUntil,
    pub source: Option<u64>,
}

impl ConsumeAtLocation {
    pub fn new(kind: Consumes) -> Self {
        Self {
            kind,
            distance_range: [10.0, 20.0],
            max_speed: gait::SPRINT,
            duration_range: [5.0, 15.0],
            post_animation_duration: 3.0,
            min_speed: gait::SNEAK,
            consuming: false,
            end_time: TimeUntil::default(),
            source: None,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ConsumeAtLocation.OnStateEnter
    pub fn enter(&mut self, env: &mut impl LivestockFsmEnv, mind: &mut Mind) -> Status {
        let Some(at) = mind.consume_location else { return Status::FAILURE };
        self.source = mind.consume_source;
        mind.consume_location = None;
        mind.consume_source = None;
        let Some(hit) = env.sample_position(at, 10.0) else { return Status::FAILURE };
        if !move_with_ramped_speed(env, hit, self.distance_range[1], self.min_speed, self.max_speed) {
            return Status::FAILURE;
        }
        self.consuming = false;
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ConsumeAtLocation.OnStateUpdate
    pub fn update(&mut self, env: &mut impl LivestockFsmEnv) -> Status {
        if !self.consuming {
            if env.has_path() {
                return Status::NONE;
            }
            let src = self.source.filter(|&s| env.entity_exists(s));
            if let Some(s) = src
                && !self.can_consume_from(env, s)
            {
                return Status::FAILURE;
            }
            self.consume(env, src);
            self.consuming = true;
            let d = env.draw_range("LivestockAnimalFSM+State_ConsumeAtLocation.OnStateUpdate", self.duration_range[0], self.duration_range[1]);
            self.end_time.set(time(env), d);
            self.set_consuming(env, true);
            return Status::NONE;
        }
        if self.has_nothing_left_to_gain(env) {
            self.set_consuming(env, false);
            return Status::SUCCESS;
        }
        let left = self.end_time.get(time(env));
        if left <= self.post_animation_duration {
            self.set_consuming(env, false);
        }
        if left <= 0.0 { Status::SUCCESS } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ConsumeAtLocation.OnStateExit
    pub fn exit(&mut self, env: &mut impl LivestockFsmEnv) {
        env.reset_path();
        self.source = None;
        self.set_consuming(env, false);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Graze.CanConsumeFrom
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Drink.CanConsumeFrom
    pub fn can_consume_from(&self, env: &mut impl LivestockFsmEnv, source: u64) -> bool {
        match self.kind {
            Consumes::Graze => env.can_eat_from(source),
            Consumes::Drink => env.can_drink_from(source),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Graze.Consume
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Drink.Consume
    pub fn consume(&self, env: &mut impl LivestockFsmEnv, source: Option<u64>) {
        match self.kind {
            Consumes::Graze => {
                let trough = source.filter(|&s| env.is_hitch_trough(s));
                env.set_grazing_from_trough(trough);
                env.record_helping_source(trough.is_some());
                if trough.is_none() {
                    let here = env.position();
                    env.register_graze(here);
                }
            }
            Consumes::Drink => {
                if let Some(s) = source {
                    env.consume_from_barrel(s);
                }
            }
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Graze.SetConsuming
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Drink.SetConsuming
    pub fn set_consuming(&self, env: &mut impl LivestockFsmEnv, consuming: bool) {
        match self.kind {
            Consumes::Graze => {
                env.set_grazing(consuming);
                if !consuming {
                    env.set_grazing_from_trough(None);
                }
            }
            Consumes::Drink => env.set_drinking(consuming),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Graze.HasNothingLeftToGain
    /// (`State_Drink` keeps the base's false.)
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn has_nothing_left_to_gain(&self, env: &mut impl LivestockFsmEnv) -> bool {
        match self.kind {
            Consumes::Graze => {
                if !env.is_grazing_from_trough() {
                    return env.fullness() >= 1.0;
                }
                if !(env.fullness() >= env.trough_fullness_ceiling()) {
                    return !env.has_trough_food_left();
                }
                true
            }
            Consumes::Drink => false,
        }
    }
}
