//! The wolf's fire and random-idle states on the shared ones: `State_Growl`, `State_Intimidated`
//! (`State_PlayAnimationRM`), `State_ApproachFire` (`State_CircleDynamic`), `State_FleeFire`
//! (`State_Flee`) and `State_PlayRandomAnimation` over [`AnimEnv`].

use super::anim::{PlayAnimation, PlayBase};
use super::circle::CircleDynamic;
use super::hunt_env::HuntEnv;
use super::predator::PredatorEnv;
use super::{AnimEnv, StateEnv};
use crate::animal::chase::Flee;
use crate::animal::env::AnimalEnv;
use crate::fsm::Status;
use crate::math;

/// `State_Growl.AlreadyGrowled`.
pub const ALREADY_GROWLED: &str = "AlreadyGrowled";
/// `State_Flee.OnStateEnter`'s `Blackboard.Remove`.
pub const HIT_BY_FIRE: &str = "HitByFire";

/// port: Rust.Ai.Gen2.State_Growl.OnStateEnter
/// `increment` = `Blackboard.Increment(AlreadyGrowled)`.
pub fn growl_enter<E: StateEnv + AnimEnv>(p: &mut PlayAnimation, e: &mut E, increment: impl FnOnce(&mut E)) -> Status {
    increment(e);
    p.enter(e)
}

/// port: Rust.Ai.Gen2.State_Intimidated.OnStateEnter
/// Succeeds without playing when the owner already faces away from the target.
pub fn intimidated_enter<E: PredatorEnv + AnimEnv>(p: &mut PlayAnimation, e: &mut E) -> Status {
    p.base.face_target = true;
    let threshold = rsf_unity::mathf::cos(std::f32::consts::PI / 2.0);
    if let Some(t) = StateEnv::find_target_position(e) {
        let away = math::normalized(math::sub(StateEnv::owner_position(e), t));
        if math::dot(e.owner_forward(), away) > threshold {
            return Status::SUCCESS;
        }
    }
    p.enter(e)
}

/// port: Rust.Ai.Gen2.State_ApproachFire.OnStateEnter
pub fn approach_fire_enter(c: &mut CircleDynamic, e: &mut impl PredatorEnv, payload_entity: Option<u64>) -> Status {
    let r = c.enter(e, payload_entity);
    PredatorEnv::set_deceleration(e, 6.0);
    c.distance_speed_range[0] = 16.0;
    r
}

/// port: Rust.Ai.Gen2.State_ApproachFire.OnStateExit
pub fn approach_fire_exit<E: PredatorEnv + HuntEnv>(c: &mut CircleDynamic, e: &mut E) {
    e.reset_deceleration();
    c.exit(e);
}

/// `State_Flee.OnStateEnter`: `Blackboard.Remove("HitByFire")`, then the base flee.
pub fn flee_enter<E: HuntEnv>(f: &mut Flee, e: &mut E) -> Status {
    e.blackboard_remove(HIT_BY_FIRE);
    f.enter(e)
}

/// `State_FleeFire`.
#[derive(Debug, Clone, PartialEq)]
pub struct FleeFire {
    pub flee: Flee,
    pub num_executions: i32,
    pub max_executions_before_min_dist: i32,
    pub min_distance: f32,
    pub max_distance: f32,
    pub time_of_last_execution: f64,
}

impl FleeFire {
    pub fn new(flee: Flee) -> Self {
        Self { flee, num_executions: 0, max_executions_before_min_dist: 2, min_distance: 8.0, max_distance: 20.0, time_of_last_execution: 0.0 }
    }

    /// port: Rust.Ai.Gen2.State_FleeFire.OnStateEnter
    pub fn enter(&mut self, e: &mut impl HuntEnv) -> Status {
        let now = AnimalEnv::now(e);
        if now - self.time_of_last_execution > 30.0 {
            self.num_executions = 0;
        }
        self.time_of_last_execution = now;
        self.flee.distance = 7.0;
        let n = self.num_executions as f32;
        self.flee.desired_distance = math::remap_clamped(n, 0.0, self.max_executions_before_min_dist as f32, self.max_distance, self.min_distance);
        self.num_executions += 1;
        flee_enter(&mut self.flee, e)
    }

    /// port: Rust.Ai.Gen2.State_FleeFire.OnStateUpdate
    pub fn update(&mut self, e: &mut impl HuntEnv) -> Status {
        if let Some(t) = AnimalEnv::find_target_position(e)
            && AnimalEnv::now(e) - self.time_of_last_execution > 1.0
            && math::distance(AnimalEnv::position(e), t) > self.flee.desired_distance
        {
            return Status::SUCCESS;
        }
        self.flee.update(e)
    }
}

/// `State_PlayRandomAnimation` over [`AnimEnv`] (the critters' runs on the montage list:
/// animal/critter_states.rs `RandomIdle`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayRandom {
    pub base: PlayBase,
    pub animations: Vec<String>,
}

impl PlayRandom {
    /// port: Rust.Ai.Gen2.State_PlayRandomAnimation.OnStateEnter
    /// `GetRandom` = `Random.Range(0, Length)`, drawn at the critters' site.
    pub fn enter<E: StateEnv + AnimEnv + AnimalEnv>(&mut self, e: &mut E) -> Status {
        let r = self.base.enter(e);
        if !self.animations.is_empty() {
            let i = e.draw_int("State_PlayRandomAnimation.OnStateEnter", 0, self.animations.len() as i32);
            let clip = self.animations[i as usize].clone();
            self.base.anim_state = e.play(Some(&clip));
        }
        r
    }
}
