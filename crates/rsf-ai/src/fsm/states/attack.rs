//! Root-motion attack and reaction states: `State_Attack`, `State_AttackWithTracking`,
//! `State_Hurt`, `State_TurnToTarget` (all `State_PlayAnimationRM`).

use super::anim::PlayAnimation;
use super::{AnimEnv, StateEnv};
use crate::agent::rotation::look_rotation_native;
use crate::fsm::Status;
use crate::math::{self, V3};
use crate::vision::Status as Seen;

/// Combat reads beyond [`StateEnv`].
pub trait CombatEnv: StateEnv {
    fn now(&self) -> f64;
    /// `AI.defaultInterpolationDelay`.
    fn default_interpolation_delay(&self) -> f32;
    fn owner_forward(&self) -> V3;
    fn owner_right(&self) -> V3;
    /// `target is BaseCombatEntity`.
    fn is_combat_entity(&self, id: u64) -> bool;
    fn non_npc_player(&self, id: u64) -> bool;
    /// `OnAttacked(damage, type, Owner, ignoreShield: false)`; `damage_type` = `DamageType` as int.
    fn on_attacked(&mut self, target: u64, damage: f32, damage_type: i32);
    fn estimated_velocity(&self, player: u64) -> V3;
    fn do_push(&mut self, player: u64, force: V3);
    fn visibility_status(&mut self, id: u64) -> Option<Seen>;
    /// `RootMotionPlayer.Track(position, speed, null)`.
    fn track(&mut self, at: V3, speed: f32);
    /// `Owner.Distance(entity)` (closest point of our bounds).
    fn owner_distance(&self, id: u64) -> f32;
    fn health(&self) -> f32;
    fn max_health(&self) -> f32;
    fn blackboard_add(&mut self, key: &str);
}

/// `DamageType.Bite`.
pub const BITE: i32 = 14;

/// port: Rust.Ai.Gen2.State_Attack.DoDamageAction
/// port: Rust.Ai.Gen2.State_AttackWithTracking.DoDamageAction
/// port: Rust.Ai.Gen2.State_AnimalBite.DoDamageAction
pub const DO_DAMAGE: &str = "DoDamage";

#[derive(Debug, Clone, PartialEq)]
pub struct Attack {
    pub play: PlayAnimation,
    pub damage: f32,
    pub delay: f32,
    pub damage_type: i32,
    pub align_to_target: bool,
}

impl Attack {
    pub fn new(play: PlayAnimation) -> Self {
        Self { play, damage: 30.0, delay: 0.5, damage_type: BITE, align_to_target: true }
    }

    /// port: Rust.Ai.Gen2.State_Attack.OnStateEnter
    /// (`Assert.IsTrue(Delay < clip length)` is a release no-op.)
    pub fn enter(&mut self, e: &mut impl CombatEnv, a: &mut impl AnimEnv) -> Status {
        if !self.play.has_animation() {
            return Status::FAILURE;
        }
        let Some(mut t) = e.find_target_position() else { return Status::FAILURE };
        if !self.play.base.face_target && self.align_to_target {
            let me = e.owner_position();
            let side = math::cross([0.0, 1.0, 0.0], math::normalize_xz(math::sub(me, t)));
            let s = if e.value("Rust.Ai.Gen2.State_Attack.OnStateEnter") > 0.5 { 1.0 } else { -1.0 };
            t = math::add(t, side.map(|x| s * x));
            e.set_owner_rotation(look_rotation_native(math::normalize_xz(math::sub(t, me))));
        }
        e.invoke(DO_DAMAGE, self.delay + e.default_interpolation_delay());
        self.play.enter(e, a)
    }

    /// port: Rust.Ai.Gen2.State_Attack.OnStateExit
    pub fn exit(&mut self, e: &mut impl CombatEnv, a: &mut impl AnimEnv) {
        e.cancel_invoke(DO_DAMAGE);
        self.play.base.exit(a);
    }

    /// port: Rust.Ai.Gen2.State_Attack.DoDamage
    pub fn do_damage(&self, e: &mut impl CombatEnv) {
        if let Some(t) = e.find_target().filter(|&t| e.is_combat_entity(t)) {
            e.on_attacked(t, self.damage, self.damage_type);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AttackWithTracking {
    pub play: PlayAnimation,
    pub damage_type: i32,
    pub damage_delay: f32,
    pub damage: f32,
    pub force_scale: f32,
    pub tracking_speed: f32,
    pub tracking_duration: f32,
    pub radius: f32,
    pub does_strafe_dodge: bool,
    pub start_time: f64,
}

/// `force`.
const FORCE: V3 = [15.0, 3.0, 15.0];

impl AttackWithTracking {
    pub fn new(play: PlayAnimation) -> Self {
        Self { play, damage_type: BITE, damage_delay: 0.5, damage: 30.0, force_scale: 1.0, tracking_speed: 90.0, tracking_duration: 9999.0, radius: 4.0, does_strafe_dodge: false, start_time: 0.0 }
    }

    /// port: Rust.Ai.Gen2.State_AttackWithTracking.OnStateEnter
    pub fn enter(&mut self, e: &mut impl CombatEnv, a: &mut impl AnimEnv) -> Status {
        self.play.base.face_target = false;
        self.start_time = e.now();
        e.invoke(DO_DAMAGE, self.damage_delay + e.default_interpolation_delay());
        self.play.enter(e, a)
    }

    /// port: Rust.Ai.Gen2.State_AttackWithTracking.OnStateUpdate
    pub fn update(&mut self, e: &mut impl CombatEnv, a: &impl AnimEnv, name: &str) -> Status {
        let window = f64::from(self.tracking_duration + e.default_interpolation_delay());
        if self.tracking_duration > 0.0 && self.tracking_speed > 0.0 && e.now() - self.start_time < window
            && let Some(t) = e.find_target()
        {
            let p = e.position(t);
            e.track(p, self.tracking_speed);
        }
        self.play.base.update(e, a, name)
    }

    /// port: Rust.Ai.Gen2.State_AttackWithTracking.DoDamage
    pub fn do_damage(&self, e: &mut impl CombatEnv) {
        let Some(t) = e.find_target().filter(|&t| e.is_combat_entity(t)) else { return };
        let player = e.non_npc_player(t).then_some(t);
        let right = e.owner_right();
        let dodged = player.is_some_and(|p| self.does_strafe_dodge && math::dot(math::normalized(e.estimated_velocity(p)), right).abs() > 0.7);
        if dodged || e.visibility_status(t).is_none_or(|s| s.time_not_visible >= 1.0) || math::distance(e.owner_position(), e.position(t)) >= self.radius {
            return;
        }
        e.on_attacked(t, self.damage, self.damage_type);
        if let Some(p) = player.filter(|_| self.force_scale > 0.0) {
            let me = e.owner_position();
            let side = if math::dot(right, math::normalize_xz(math::sub(e.position(p), me))) > 0.0 { right } else { right.map(|x| -x) };
            let fwd = e.owner_forward();
            // TODO(exact): Vector3 operator chain narrowed per step; Mono may not widen across operators.
            let v = math::add(math::add(fwd.map(|x| x * FORCE[2]), side.map(|x| x * FORCE[0])), [0.0, FORCE[1], 0.0]);
            e.do_push(p, v.map(|x| x * self.force_scale));
        }
    }

    /// port: Rust.Ai.Gen2.State_AttackWithTracking.OnStateExit
    pub fn exit(&mut self, e: &mut impl CombatEnv, a: &mut impl AnimEnv) {
        e.cancel_invoke(DO_DAMAGE);
        self.play.base.exit(a);
    }
}

pub use super::react::{Hit, Hurt, TurnToTarget};
