//! `CritterAnimalFSM`'s own state bodies and guards (rabbit, squirrel, frog, crabs). Its Roam,
//! Flee/startle and Dead are the shared bodies. Not ported: hearing (`Trans_LoudNoiseNearby` is
//! false: no `OnHeardNoise`), FrogFSM's `stopIdle` and nav target, `State_Patrol_Points`.

use super::critter::Mind;
use super::env::{AnimalEnv, Gait, MontageId};
use super::eqs;
use crate::fsm::Status;
use crate::math::{self, V3};
use crate::montage::Clip;

/// What the critter bodies need beyond [`AnimalEnv`].
pub trait CritterEnv: AnimalEnv {
    /// `CritterAnimal.SetDeactivatedFlag` (Reserved12, networked) + `Agent.Pause/Unpause(state)`.
    fn set_deactivated(&mut self, on: bool);
    /// `CritterAnimal.SetNetworkedFlag`: `StartSetFlags(SendNetworkUpdate).Set(flag, value)`.
    fn set_networked_flag(&mut self, flag: i32, on: bool);
    /// port: Rust.Ai.Gen2.CritterAnimal.SetDeactivatedFlag
    fn set_deactivated_flag(&mut self, toggle: bool) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimal.SetDeactivatedFlag");
        self.set_networked_flag(0x200000, toggle);
    }
    /// port: Rust.Ai.Gen2.CritterAnimal.SetInterested
    fn set_interested(&mut self, on: bool) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimal.SetInterested");
        self.set_networked_flag(0x10000, on);
    }
    fn is_interested(&mut self) -> bool;
    /// `TerrainMeta.TopologyMap.GetTopology(p)`; None = no topology map.
    fn topology(&mut self, p: V3) -> Option<i32>;
}

/// `CritterAnimalFSM.State_Deactivate`.
pub struct Deactivate;

impl Deactivate {
    /// port: Rust.Ai.Gen2.CritterAnimalFSM+State_Deactivate.OnStateEnter
    pub fn enter(env: &mut impl CritterEnv) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+State_Deactivate.OnStateEnter");
        env.set_deactivated(true);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.CritterAnimalFSM+State_Deactivate.OnStateExit
    pub fn exit(env: &mut impl CritterEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+State_Deactivate.OnStateExit");
        env.set_deactivated(false);
    }
}

/// `State_PlayRandomAnimation` (`FaceTarget` off on every critter idle).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RandomIdle {
    pub clips: Vec<Clip>,
    pub anim: Option<MontageId>,
}

impl RandomIdle {
    /// port: Rust.Ai.Gen2.State_PlayRandomAnimation.OnStateEnter
    pub fn enter(&mut self, env: &mut impl AnimalEnv) -> Status {
        if !self.clips.is_empty() {
            let i = env.draw_int("State_PlayRandomAnimation.OnStateEnter", 0, self.clips.len() as i32);
            let c = self.clips[i as usize].clone();
            self.anim = Some(env.play_montage(&c, 1.0, true));
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_PlayAnimationBase.OnStateUpdate
    pub fn update(&mut self, env: &mut impl AnimalEnv) -> Status {
        match self.anim {
            None => Status::FAILURE,
            Some(a) if !env.montage_playing(a) => Status::SUCCESS,
            Some(_) => Status::NONE,
        }
    }

    /// port: Rust.Ai.Gen2.State_PlayAnimationBase.OnStateExit
    pub fn exit(&mut self, env: &mut impl AnimalEnv) {
        if let Some(a) = self.anim.take() {
            env.stop_montage(a, true);
        }
    }
}

/// `CritterAnimalFSM.State_Interested`.
#[derive(Debug, Clone, PartialEq)]
pub struct Interested {
    pub distance: [f32; 2],
    pub min_speed: Gait,
    pub max_speed: Gait,
    pub duration: [f32; 2],
    pub post_animation: f32,
    /// `phase` (kept across entries: vanilla's stale-phase quirk), true = InvestigatingInterest.
    pub investigating: bool,
    /// `interestEndTime` (a `TimeUntil`'s end, `Time.time`).
    pub end: f32,
}

impl Default for Interested {
    fn default() -> Self {
        Self { distance: [10.0, 20.0], min_speed: 0, max_speed: 4, duration: [5.0, 15.0], post_animation: 3.0, investigating: false, end: 0.0 }
    }
}

/// `TimeUntil`'s remaining time.
fn until(env: &impl AnimalEnv, end: f32) -> f32 {
    end - env.now() as f32
}

impl Interested {
    /// port: Rust.Ai.Gen2.CritterAnimalFSM+State_Interested.OnStateEnter
    pub fn enter(&mut self, env: &mut impl CritterEnv, mind: &mut Mind) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+State_Interested.OnStateEnter");
        let Some(v) = mind.location.take() else { return Status::NONE };
        let Some(hit) = env.sample_position(v, 10.0) else { return Status::FAILURE };
        let d = math::distance(env.position(), hit);
        if !env.set_destination(hit, true, Default::default()) {
            return Status::FAILURE;
        }
        env.set_speed_ratio(math::inverse_lerp(0.0, self.distance[1], d), self.min_speed, self.max_speed);
        self.investigating = false;
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.CritterAnimalFSM+State_Interested.OnStateUpdate
    pub fn update(&mut self, env: &mut impl CritterEnv, mind: &mut Mind) -> Status {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+State_Interested.OnStateUpdate");
        if !self.investigating {
            if env.has_path() {
                return Status::NONE;
            }
            self.investigating = true;
            self.end = env.now() as f32 + env.draw_range("CritterAnimalFSM+State_Interested.OnStateUpdate", self.duration[0], self.duration[1]);
            env.set_interested(true);
            return Status::NONE;
        }
        if until(env, self.end) <= self.post_animation && env.is_interested() {
            env.set_interested(false);
        }
        if until(env, self.end) <= 0.0 {
            mind.last_interest = env.now() as f32;
            return Status::SUCCESS;
        }
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.CritterAnimalFSM+State_Interested.OnStateExit
    pub fn exit(env: &mut impl CritterEnv) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+State_Interested.OnStateExit");
        env.reset_path();
        env.set_interested(false);
    }
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM+Trans_IsInterestingLocationInRange.EvaluateInternal
pub fn interesting_location(env: &mut impl CritterEnv, mind: &mut Mind, search_radius: f32, topology: i32, timeout: f32) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+Trans_IsInterestingLocationInRange.EvaluateInternal");
    if env.now() as f32 - mind.last_interest <= timeout {
        return false;
    }
    let center = env.nav_position();
    for p in eqs::donut_shape(env, center, search_radius, 8) {
        if let Some(hit) = env.sample_position(p, 10.0)
            && env.topology(hit).is_some_and(|t| t & topology != 0)
        {
            mind.location = Some(hit);
            return true;
        }
    }
    false
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM+Trans_RecentlyHurt.EvaluateInternal
/// `last_attacked` = `lastAttackedTime` (0 = never).
pub fn recently_hurt(now: f32, last_attacked: f32, threshold: f32) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+Trans_RecentlyHurt.EvaluateInternal");
    last_attacked > 0.0 && now - last_attacked < threshold
}
