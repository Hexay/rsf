//! `State_CrocCharge`: rush the target with a 6 s sprint stamina and surprise bursts on timers;
//! `State_CrocIntimidate` (a health-scaled hold) and `State_CrocTurn` (a 90/180 turn clip).

use super::anim::PlayAnimation;
use super::attack::CombatEnv;
use super::react::signed_angle_up;
use super::AnimEnv;
use crate::fsm::Status;
use crate::math::{self, V3};
use crate::vision::status::WaterInfo;

pub trait CrocEnv: CombatEnv {
    fn agent_is_swimming(&self) -> bool;
    fn agent_can_swim(&self) -> bool;
    /// `Agent._acceleration.Value = a`.
    fn set_acceleration(&mut self, a: f32);
    fn owner_health_fraction(&self) -> f32;
    /// `BaseCombatEntity.lastAttackedTime` and `Time.time`.
    fn last_attacked_time(&self) -> f32;
    fn time(&self) -> f32;
    fn remaining_distance(&self) -> f32;
    /// `modelState.sprinting` of a player.
    fn sprinting(&self, player: u64) -> bool;
    /// `GetVisibilityStatus(id)`: `isInWaterCached` and then `lastWaterInfo`.
    fn water_cached(&mut self, id: u64) -> Option<WaterInfo>;
    fn desired_swim_depth_default(&self) -> f32;
    fn set_desired_swim_depth(&mut self, d: f32);
}

/// `maxChargeDuration`.
const MAX_CHARGE: f32 = 6.0;
/// port: Rust.Ai.Gen2.State_CrocCharge.ReallowChargingAction
pub const REALLOW: &str = "ResetStamina";
/// port: Rust.Ai.Gen2.State_CrocCharge.SurpriseAction
pub const SURPRISE: &str = "Surprise";
/// port: Rust.Ai.Gen2.State_CrocCharge.ResetSurpriseAction
pub const RESET_SURPRISE: &str = "ResetSurprise";
/// `RustNavMeshAgent.Speeds.Sneak` / `.FullSprint`.
const SNEAK: i32 = 0;
const FULL_SPRINT: i32 = 5;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CrocCharge {
    pub remaining_charge_duration: f32,
    pub next_surprise_time: f64,
}

impl CrocCharge {
    /// port: Rust.Ai.Gen2.State_CrocCharge.OnStateEnter
    pub fn enter(&mut self, e: &mut impl CrocEnv, payload_entity: Option<u64>) -> Status {
        self.reset_stamina();
        self.reset_surprise(e);
        if let Some(p) = payload_entity {
            e.try_set_target(p);
        }
        e.agent_reset_path();
        match self.get_move_destination(e) {
            Some(d) if e.agent_set_destination(d, false, None, None) => Status::NONE,
            _ => Status::FAILURE,
        }
    }

    /// port: Rust.Ai.Gen2.State_CrocCharge.OnStateExit
    pub fn exit(&mut self, e: &mut impl CrocEnv) {
        e.agent_reset_path();
    }

    /// port: Rust.Ai.Gen2.State_CrocCharge.ResetStamina
    pub fn reset_stamina(&mut self) {
        self.remaining_charge_duration = MAX_CHARGE;
    }

    /// port: Rust.Ai.Gen2.State_CrocCharge.ResetSurprise
    pub fn reset_surprise(&mut self, e: &mut impl CrocEnv) {
        let n = e.range("Rust.Ai.Gen2.State_CrocCharge.ResetSurprise", 3.0, 6.0);
        e.invoke(SURPRISE, n);
        let m = e.range("Rust.Ai.Gen2.State_CrocCharge.ResetSurprise", 3.0, 6.0);
        e.invoke(RESET_SURPRISE, n + m);
    }

    /// port: Rust.Ai.Gen2.State_CrocCharge.Surprise
    pub fn surprise(&mut self, e: &mut impl CrocEnv) {
        self.next_surprise_time = e.now() + f64::from(e.range("Rust.Ai.Gen2.State_CrocCharge.Surprise", 3.0, 6.0));
    }

    /// port: Rust.Ai.Gen2.State_CrocCharge.OnStateUpdate
    pub fn update(&mut self, e: &mut impl CrocEnv, dt: f32) -> Status {
        let Some(t) = e.find_target() else { return Status::SUCCESS };
        e.set_acceleration(20.0);
        let mut ratio = math::remap_clamped(e.owner_health_fraction(), 1.0, 0.3, 0.0, 1.0);
        let now = e.now();
        let mut exempt = false;
        let last_hit = e.last_attacked_time();
        if e.agent_is_swimming() {
            exempt = true;
            e.set_acceleration(2.5);
            ratio = 1.0;
        } else if last_hit > 0.0 && f64::from(e.time()) < f64::from(last_hit) + 0.5 {
            exempt = true;
            ratio = 1.0;
        } else if now > self.next_surprise_time && now < self.next_surprise_time + 0.5 {
            ratio = 1.0;
        } else if e.remaining_distance() < 4.0 {
            exempt = true;
            ratio = 1.0;
        } else if e.non_npc_player(t) && e.sprinting(t) && math::dot(math::normalized(e.estimated_velocity(t)), e.owner_forward()) > 0.5 {
            e.set_acceleration(2.0);
            ratio = 1.0;
        }
        if !exempt && ratio >= 1.0 {
            let before = self.remaining_charge_duration;
            self.remaining_charge_duration -= dt;
            if before > 0.0 && self.remaining_charge_duration <= 0.0 {
                e.invoke(REALLOW, 6.0);
            }
        }
        if !exempt && self.remaining_charge_duration <= 0.0 {
            ratio = ratio.min(0.3);
        }
        e.agent_set_speed_ratio(ratio, SNEAK, FULL_SPRINT, 0);
        if let Some(wi) = e.water_cached(t) {
            let d = e.desired_swim_depth_default().max(wi.current_depth - 1.0);
            e.set_desired_swim_depth(d);
        }
        match self.get_move_destination(e) {
            Some(d) if e.agent_set_destination(d, false, None, None) => Status::NONE,
            _ => Status::FAILURE,
        }
    }

    /// port: Rust.Ai.Gen2.State_CrocCharge.GetMoveDestination
    /// World position (the agent's `WorldToNavSpace` is the env's).
    pub fn get_move_destination(&self, e: &mut impl CrocEnv) -> Option<V3> {
        let t = e.find_target()?;
        let mut p = e.position(t);
        if e.non_npc_player(t) && e.agent_can_swim()
            && let Some(wi) = e.water_cached(t)
        {
            p[1] = wi.terrain_height;
        }
        Some(p)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CrocIntimidate {
    pub remaining_duration: f32,
}

impl CrocIntimidate {
    /// port: Rust.Ai.Gen2.State_CrocIntimidate.OnStateEnter
    /// (`Owner is BaseCombatEntity`: a crocodile always is.)
    pub fn enter(&mut self, e: &mut impl CrocEnv) -> Status {
        self.remaining_duration = math::remap_clamped(e.owner_health_fraction(), 1.0, 0.3, 5.0, 0.0);
        if self.remaining_duration == 0.0 { Status::SUCCESS } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.State_CrocIntimidate.OnStateUpdate
    pub fn update(&mut self, dt: f32) -> Status {
        if self.remaining_duration > 0.0 {
            self.remaining_duration -= dt;
            if self.remaining_duration <= 0.0 {
                return Status::SUCCESS;
            }
        }
        Status::NONE
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CrocTurn {
    pub play: PlayAnimation,
    pub turn90_l: Option<String>,
    pub turn90_r: Option<String>,
    pub turn180: Option<String>,
}

impl CrocTurn {
    /// port: Rust.Ai.Gen2.State_CrocTurn.OnStateEnter
    pub fn enter(&mut self, e: &mut (impl CombatEnv + AnimEnv)) -> Status {
        let Some(p) = e.find_target_position() else { return Status::FAILURE };
        let to = math::normalized(math::sub(p, e.owner_position()));
        let n = signed_angle_up(e.owner_forward(), to);
        self.play.animation = if n.abs() > 130.0 {
            self.turn180.clone()
        } else if n > 0.0 {
            self.turn90_r.clone()
        } else {
            self.turn90_l.clone()
        };
        self.play.enter(e)
    }
}
