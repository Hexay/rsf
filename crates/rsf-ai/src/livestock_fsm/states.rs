//! `LivestockAnimalFSM`'s pose and companion states: Rest, GetUp, RaiseHead, StayNearMother /
//! ReturnToHerd, and LivestockRoam's overrides. `base.*` of a plain `FSMStateBase` is `None`.

use super::geo::gait;
use super::{BaseStateEnv, LivestockFsmEnv, Mind, move_with_ramped_speed, time};
use crate::animal::env::Gait;
use crate::fsm::Status;
use crate::math::{self, V3};
use crate::montage::Clip;
use crate::timer::{TimeSince, TimeUntil};

/// `State_Rest`.
#[derive(Debug, Clone, PartialEq)]
pub struct Rest {
    pub resting_pose: bool,
    pub duration_range: [f32; 2],
    pub night_scale: f32,
    pub stand_up_duration: f32,
    pub stay_down_until: TimeUntil,
    pub standing_up_time: f32,
    pub getting_up: bool,
    pub stood_up: TimeSince,
    pub has_stood_up: bool,
}

impl Default for Rest {
    fn default() -> Self {
        Self {
            resting_pose: false,
            duration_range: [40.0, 70.0],
            night_scale: 0.35,
            stand_up_duration: 2.5,
            stay_down_until: TimeUntil::default(),
            standing_up_time: 0.0,
            getting_up: false,
            stood_up: TimeSince::default(),
            has_stood_up: false,
        }
    }
}

impl Rest {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Rest.get_HasRestingPose
    pub fn has_resting_pose(&self) -> bool {
        self.resting_pose
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Rest.get_SinceStoodUp
    pub fn since_stood_up(&self, now: f32) -> f32 {
        if !self.has_stood_up {
            return f32::MAX;
        }
        self.stood_up.get(now)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Rest.OnStateEnter
    pub fn enter(&mut self, env: &mut impl LivestockFsmEnv) -> Status {
        self.getting_up = false;
        self.standing_up_time = 0.0;
        let mut d = env.draw_range("LivestockAnimalFSM+State_Rest.OnStateEnter", self.duration_range[0], self.duration_range[1]);
        d *= if env.is_night() { self.night_scale } else { env.age_rest_duration_scale() };
        env.set_resting(true);
        self.stay_down_until.set(time(env), d);
        env.reset_path();
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Rest.OnStateUpdate
    pub fn update(&mut self, env: &mut impl LivestockFsmEnv, dt: f32) -> Status {
        if !self.getting_up {
            if self.stay_down_until.get(time(env)) > 0.0 && !env.is_starving() {
                return Status::NONE;
            }
            self.getting_up = true;
            env.set_resting(false);
        }
        self.standing_up_time += dt;
        if self.standing_up_time > self.stand_up_duration { Status::SUCCESS } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Rest.OnStateExit
    pub fn exit(&mut self, env: &mut impl LivestockFsmEnv) {
        if !env.is_dead() {
            env.set_resting(false);
        }
        self.stood_up.set(time(env), 0.0);
        self.has_stood_up = true;
    }
}

/// `State_GetUp` (a `State_PlayAnimation`; `animation` = its `Animation`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GetUp {
    pub scramble_from_sleep: Option<Clip>,
    pub scramble_from_rest: Option<Clip>,
    pub animation: Option<Clip>,
}

impl GetUp {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_GetUp.OnStateEnter
    pub fn enter(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv), mind: &Mind) -> Status {
        env.reset_path();
        self.animation = if mind.startled_out_of_sleep { self.scramble_from_sleep.clone() } else { self.scramble_from_rest.clone() };
        env.set_resting(false);
        env.set_sleeping(false);
        env.set_lying_in(false);
        if self.animation.is_none() {
            return Status::NONE;
        }
        env.play_animation_enter(self.animation.as_ref())
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_GetUp.OnStateUpdate
    pub fn update(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv), dt: f32) -> Status {
        if self.animation.is_none() {
            return if env.is_off_its_feet() { Status::NONE } else { Status::SUCCESS };
        }
        let s = env.play_animation_update(dt);
        if s != Status::NONE {
            env.mark_on_its_feet();
        }
        s
    }
}

/// `State_RaiseHead`.
pub struct RaiseHead;

impl RaiseHead {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_RaiseHead.OnStateEnter
    pub fn enter(env: &mut impl LivestockFsmEnv) -> Status {
        env.reset_path();
        env.set_grazing(false);
        env.set_drinking(false);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_RaiseHead.OnStateUpdate
    pub fn update(env: &mut impl LivestockFsmEnv) -> Status {
        if !env.is_head_down() { Status::SUCCESS } else { Status::NONE }
    }
}

/// `State_StayNearMother`, or `State_ReturnToHerd` when `herd`.
#[derive(Debug, Clone, PartialEq)]
pub struct StayNearMother {
    pub herd: bool,
    pub min_speed: Gait,
    pub max_speed: Gait,
    pub dependent_max_speed: Gait,
    pub full_speed_distance: f32,
    pub reunited_distance: f32,
    pub return_timeout: f32,
    pub retry_delay: f32,
    pub companion: Option<u64>,
    pub return_deadline: TimeUntil,
    pub walk_failed: bool,
}

impl StayNearMother {
    pub fn new(herd: bool) -> Self {
        Self {
            herd,
            min_speed: gait::WALK,
            max_speed: gait::RUN,
            dependent_max_speed: gait::WALK,
            full_speed_distance: 25.0,
            reunited_distance: 4.0,
            return_timeout: 30.0,
            retry_delay: 15.0,
            companion: None,
            return_deadline: TimeUntil::default(),
            walk_failed: false,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_StayNearMother.FindCompanion
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ReturnToHerd.FindCompanion
    pub fn find_companion(&self, env: &mut impl LivestockFsmEnv) -> Option<u64> {
        if self.herd { env.find_herd_to_return_to() } else { env.mother() }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_StayNearMother.OnStateEnter
    pub fn enter(&mut self, env: &mut impl LivestockFsmEnv) -> Status {
        self.companion = None;
        self.walk_failed = false;
        let Some(c) = self.find_companion(env).filter(|&c| !env.entity_is_dead(c)) else { return Status::FAILURE };
        self.companion = Some(c);
        self.return_deadline.set(time(env), self.return_timeout);
        if !self.move_to_companion(env, c) {
            return self.give_up();
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_StayNearMother.OnStateUpdate
    pub fn update(&mut self, env: &mut impl LivestockFsmEnv) -> Status {
        if env.is_leading() {
            return Status::FAILURE;
        }
        let Some(c) = self.companion.filter(|&c| env.entity_exists(c) && !env.entity_is_dead(c)) else { return Status::FAILURE };
        if self.return_deadline.get(time(env)) <= 0.0 {
            return self.give_up();
        }
        let p = env.entity_position(c);
        if math::distance(env.position(), p) <= self.reunited_distance {
            return Status::SUCCESS;
        }
        if math::distance(env.agent_destination(), p) > self.reunited_distance && !self.move_to_companion(env, c) {
            return self.give_up();
        }
        if !env.has_path() {
            return self.give_up();
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_StayNearMother.OnStateExit
    pub fn exit(&mut self, env: &mut impl LivestockFsmEnv, mind: &mut Mind) {
        env.reset_path();
        self.companion = None;
        if self.walk_failed {
            mind.next_companion_search.set(time(env), self.retry_delay);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_StayNearMother.GiveUp
    fn give_up(&mut self) -> Status {
        self.walk_failed = true;
        Status::FAILURE
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_StayNearMother.MoveToCompanion
    pub fn move_to_companion(&self, env: &mut impl LivestockFsmEnv, target: u64) -> bool {
        let max = if env.is_dependent() { self.dependent_max_speed } else { self.max_speed };
        let p = env.entity_position(target);
        move_with_ramped_speed(env, p, self.full_speed_distance, self.min_speed, max)
    }
}

/// `State_LivestockRoam`'s overrides of `State_Roam`.
pub struct LivestockRoam;

impl LivestockRoam {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_LivestockRoam.get_HomePosition
    pub fn home_position(env: &mut impl LivestockFsmEnv) -> V3 {
        env.home_position()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_LivestockRoam.get_HealsWhenUndisturbed
    pub fn heals_when_undisturbed() -> bool {
        false
    }
}
