//! `State_Hurt` (stagger or flinch, re-target the attacker) and `State_TurnToTarget`.

use super::anim::PlayAnimation;
use super::attack::CombatEnv;
use super::AnimEnv;
use crate::fsm::Status;
use crate::math::{self, V3};

/// The payload's `HitInfo` as `State_Hurt` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub attack_normal: V3,
    /// `damageTypes.Total()`.
    pub damage_total: f32,
    /// `damageTypes.Has(DamageType.Heat)`.
    pub has_heat: bool,
    /// `Initiator` when it is a `BaseCombatEntity`.
    pub initiator: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hurt {
    pub play: PlayAnimation,
    pub strong_hit_l: Option<String>,
    pub strong_hit_r: Option<String>,
    pub weak_hit: Option<String>,
    pub stagger_ratio: f32,
}

impl Hurt {
    pub fn new(play: PlayAnimation) -> Self {
        Self { play, strong_hit_l: None, strong_hit_r: None, weak_hit: None, stagger_ratio: 0.5 }
    }

    /// port: Rust.Ai.Gen2.State_Hurt.HasStaggerAnimation
    pub fn has_stagger_animation(&self) -> bool {
        self.strong_hit_l.is_some() && self.strong_hit_r.is_some()
    }

    /// port: Rust.Ai.Gen2.State_Hurt.PickStrongHit
    pub fn pick_strong_hit(&self, hit: &Hit, owner_right: V3) -> Option<String> {
        if math::dot(hit.attack_normal, owner_right) > 0.0 { self.strong_hit_l.clone() } else { self.strong_hit_r.clone() }
    }

    pub fn should_stagger(&self, health: f32, max_health: f32, hit: &Hit) -> bool {
        should_stagger(self.stagger_ratio, health, max_health, hit.damage_total)
    }

    /// port: Rust.Ai.Gen2.State_Hurt.OnStateEnter
    /// `hit` None = no HitInfo payload (vanilla logs, then throws on the null; we fail).
    pub fn enter(&mut self, e: &mut impl CombatEnv, a: &mut impl AnimEnv, hit: Option<&Hit>, name: &str) -> Status {
        let Some(hit) = hit else {
            if e.log_issues() {
                e.log_error(format!("Entering {name} without HitInfo payload, this should not happen and may cause issues with stats tracking."));
            }
            // TODO(exact): vanilla NREs on payload.hitInfo.damageTypes here.
            return Status::FAILURE;
        };
        if hit.has_heat {
            e.blackboard_add("HitByFire");
        }
        self.play.animation = if self.weak_hit.is_none() || self.should_stagger(e.health(), e.max_health(), hit) {
            self.pick_strong_hit(hit, e.owner_right())
        } else {
            self.weak_hit.clone()
        };
        if let Some(att) = hit.initiator {
            let retarget = match e.find_target() {
                Some(t) => e.owner_distance(att) < 16.0 || (!e.non_npc_player(t) && e.non_npc_player(att)),
                None => true,
            };
            if retarget {
                e.try_set_target(att);
            }
        }
        self.play.enter(e, a)
    }
}

/// port: Rust.Ai.Gen2.State_Hurt.ShouldStagger
/// `damage_total` = `hitInfo.damageTypes.Total()`; `health` before the damage.
pub fn should_stagger(stagger_ratio: f32, health: f32, max_health: f32, damage_total: f32) -> bool {
    let after = health - damage_total;
    let threshold = max_health * stagger_ratio;
    health > threshold && after < threshold
}

#[derive(Debug, Clone, PartialEq)]
pub struct TurnToTarget {
    pub play: PlayAnimation,
    pub turn_left: Option<String>,
    pub turn_right: Option<String>,
    pub turn_about: Option<String>,
    pub about_face_angle: f32,
}

/// `Vector3.SignedAngle(from, to, up)`.
fn signed_angle_up(from: V3, to: V3) -> f32 {
    let a = math::angle(from, to);
    let cy = from[2] * to[0] - from[0] * to[2];
    if cy >= 0.0 { a } else { -a }
}

impl TurnToTarget {
    pub fn new(play: PlayAnimation) -> Self {
        Self { play, turn_left: None, turn_right: None, turn_about: None, about_face_angle: 130.0 }
    }

    /// port: Rust.Ai.Gen2.State_TurnToTarget.HasTurnAnimation
    pub fn has_turn_animation(&self) -> bool {
        self.turn_left.is_some() || self.turn_right.is_some() || self.turn_about.is_some()
    }

    /// port: Rust.Ai.Gen2.State_TurnToTarget.FindTurnTarget
    pub fn find_turn_target(&self, e: &mut impl CombatEnv) -> Option<V3> {
        e.find_target_position()
    }

    /// port: Rust.Ai.Gen2.State_TurnToTarget.OnStateEnter
    pub fn enter(&mut self, e: &mut impl CombatEnv, a: &mut impl AnimEnv) -> Status {
        if !self.has_turn_animation() {
            return Status::FAILURE;
        }
        let Some(p) = self.find_turn_target(e) else { return Status::FAILURE };
        let to = math::normalize_xz(math::sub(p, e.owner_position()));
        let n = signed_angle_up(e.owner_forward(), to);
        let first = |xs: [&Option<String>; 3]| xs.into_iter().find_map(|x| x.clone());
        let (l, r, about) = (&self.turn_left, &self.turn_right, &self.turn_about);
        self.play.animation = if n.abs() > self.about_face_angle {
            first([about, if n > 0.0 { r } else { l }, &None])
        } else if n > 0.0 {
            first([r, about, l])
        } else {
            first([l, about, r])
        };
        self.play.enter(e, a)
    }
}
