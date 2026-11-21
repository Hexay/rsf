//! `LivestockAnimalFSM`'s hit reactions and attack: LivestockHurt, TurnAndRun, ShovingAttack.

use super::geo::{self, gait, magnitude_xz, normalize_xz};
use super::{BaseStateEnv, Hit, LivestockFsmEnv};
use crate::animal::env::Gait;
use crate::fsm::Status;
use crate::math::{self, add, sub};
use crate::montage::Clip;

/// `State_LivestockHurt` (`weak_hit_additive` is its `State_HurtWithAdditive.WeakHitAdditive`).
#[derive(Debug, Clone, PartialEq)]
pub struct LivestockHurt {
    pub stand_knockdown: Option<Clip>,
    pub canter_knockdown: Option<Clip>,
    pub canter_from: Gait,
    pub weak_hit_additive: Option<Clip>,
}

impl Default for LivestockHurt {
    fn default() -> Self {
        Self { stand_knockdown: None, canter_knockdown: None, canter_from: gait::JOG, weak_hit_additive: None }
    }
}

impl LivestockHurt {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_LivestockHurt.get_HasStaggerAnimation
    pub fn has_stagger_animation(&self) -> bool {
        self.stand_knockdown.is_some() || self.canter_knockdown.is_some()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_LivestockHurt.PickStrongHit
    pub fn pick_strong_hit(&self, env: &mut impl LivestockFsmEnv) -> Option<Clip> {
        let cantering = env.agent_velocity_magnitude() >= env.gait_speed(self.canter_from);
        let (a, b) = if cantering { (&self.canter_knockdown, &self.stand_knockdown) } else { (&self.stand_knockdown, &self.canter_knockdown) };
        a.clone().or_else(|| b.clone())
    }
}

/// `State_TurnAndRun` (a `State_PlayAnimationRM`; `animation` = its `Animation`).
#[derive(Debug, Clone, PartialEq)]
pub struct TurnAndRun {
    pub turn_left: Option<Clip>,
    pub turn_right: Option<Clip>,
    pub turn_about: Option<Clip>,
    pub max_speed_to_turn: f32,
    pub frontal_dot: f32,
    pub animation: Option<Clip>,
}

impl Default for TurnAndRun {
    fn default() -> Self {
        Self { turn_left: None, turn_right: None, turn_about: None, max_speed_to_turn: 1.0, frontal_dot: 0.35, animation: None }
    }
}

fn first(c: [&Option<Clip>; 3]) -> Option<Clip> {
    c.into_iter().find_map(|x| x.clone())
}

impl TurnAndRun {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_TurnAndRun.get_HasTurnAnimation
    pub fn has_turn_animation(&self) -> bool {
        self.turn_about.is_some() || self.turn_left.is_some() || self.turn_right.is_some()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_TurnAndRun.ShouldBridgeToFlee
    pub fn should_bridge_to_flee(&self, env: &mut impl LivestockFsmEnv, hit: Option<&Hit>) -> bool {
        let Some(hit) = hit.filter(|_| self.has_turn_animation()) else { return false };
        if env.agent_velocity_magnitude() > self.max_speed_to_turn {
            return false;
        }
        math::dot(hit.attack_normal, env.forward()) < 0.0 - self.frontal_dot
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_TurnAndRun.OnStateEnter
    pub fn enter(&mut self, env: &mut (impl LivestockFsmEnv + BaseStateEnv), hit: Option<&Hit>) -> Status {
        self.animation = self.pick_turn(env, hit);
        env.play_animation_rm_enter(self.animation.as_ref())
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_TurnAndRun.PickTurn
    pub fn pick_turn(&self, env: &mut impl LivestockFsmEnv, hit: Option<&Hit>) -> Option<Clip> {
        let (l, r, a) = (&self.turn_left, &self.turn_right, &self.turn_about);
        let Some(hit) = hit else { return first([a, l, r]) };
        let d = math::dot(hit.attack_normal, env.right());
        if d < 0.0 - self.frontal_dot {
            return first([l, a, r]);
        }
        if d > self.frontal_dot {
            return first([r, a, l]);
        }
        first([a, l, r])
    }
}

/// `State_ShovingAttack`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShovingAttack {
    pub push_force: [f32; 2],
    pub hit_range: f32,
    pub hit_angle: f32,
}

impl Default for ShovingAttack {
    fn default() -> Self {
        Self { push_force: [4.0, 16.0], hit_range: 2.5, hit_angle: 60.0 }
    }
}

impl ShovingAttack {
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ShovingAttack.DoDamage
    /// `damage` / `damage_type` = its `State_Attack.Damage` / `DamageType`.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn do_damage(&self, env: &mut impl LivestockFsmEnv, damage: f32, damage_type: i32) {
        let Some(t) = env.find_target().filter(|&t| env.is_combat_entity(t)) else { return };
        let v = sub(env.entity_position(t), env.position());
        let flat = normalize_xz(v);
        let in_reach = !(magnitude_xz(v) > self.hit_range);
        if in_reach && (!(self.hit_angle < 180.0) || !(math::angle(env.forward(), flat) > self.hit_angle)) {
            env.on_attacked(t, damage, damage_type);
            if env.is_non_npc_player(t) {
                let push = add(geo::scale(flat, self.push_force[1]), [0.0, self.push_force[0], 0.0]);
                env.do_push(t, push);
            }
        }
    }
}
