//! The generic states' remaining members: `State_Roam`'s home and reset, `State_Dead`'s death-clip
//! check and actions, `State_AnimalMontage`'s base enter, and `JellyfishFSM.State_Drift`.

use crate::animal::dead::Dead;
use crate::animal::env::AnimalEnv;
use crate::animal::states::{MontageLoop, Roam};
use crate::fsm::Status;
use crate::math::{V3, clamp01};
use crate::timer::TimeUntil;

/// The owner's health calls `State_Roam.Reset` makes.
pub trait HealEnv {
    /// A `BaseCombatEntity` owner's (`healthFraction`, `SecondsSinceAttacked`); None: not one.
    fn combat_health(&mut self) -> Option<(f32, f32)>;
    /// `Owner.MaxHealth()`.
    fn max_health(&mut self) -> f32;
    /// `BaseCombatEntity.SetHealth(v)`.
    fn set_health(&mut self, v: f32);
}

/// The owner entity's core calls the resets and `State_Dead` make.
pub trait OwnerEnv: HealEnv {
    /// `Senses.ClearTarget()`.
    fn clear_target(&mut self);
    /// `Blackboard.Clear()`.
    fn blackboard_clear(&mut self);
    /// `Owner.Kill()`.
    fn kill(&mut self);
}

/// port: Rust.Ai.Gen2.State_Roam.get_HealsWhenUndisturbed
pub const HEALS_WHEN_UNDISTURBED: bool = true;

/// port: Rust.Ai.Gen2.State_Roam.Reset
/// `heals` = `HealsWhenUndisturbed` (a subclass may override it).
pub fn roam_reset(env: &mut impl OwnerEnv, heals: bool) {
    env.clear_target();
    env.blackboard_clear();
    roam_heal(env, heals);
}

/// `State_Roam.Reset`'s heal, after its `ClearTarget` and `Blackboard.Clear`.
pub fn roam_heal(env: &mut impl HealEnv, heals: bool) {
    if heals
        && let Some((fraction, since)) = env.combat_health()
        && fraction < 1.0
        && since > 120.0
    {
        let h = env.max_health();
        env.set_health(h);
    }
}

impl Roam {
    /// port: Rust.Ai.Gen2.State_Roam.SetHomeRadiusScale
    /// `authored` = the state's `authoredHomeRadius` (NonSerialized, -1 until the first call).
    pub fn set_home_radius_scale(&mut self, authored: &mut f32, scale: f32) {
        if *authored < 0.0 {
            *authored = self.home_radius;
        }
        self.home_radius = *authored * clamp01(scale);
    }

    /// port: Rust.Ai.Gen2.State_Roam.get_HomePosition
    pub fn home_position(&self, env: &mut impl AnimalEnv) -> V3 {
        self.spawn.unwrap_or_else(|| env.position())
    }
}

/// port: Rust.Ai.Gen2.State_Dead.StartRagdollAction
pub const START_RAGDOLL: &str = "StartRagdoll";
/// port: Rust.Ai.Gen2.State_Dead.KillOwnerAction
pub const KILL_OWNER: &str = "KillOwner";

impl Dead {
    /// port: Rust.Ai.Gen2.State_Dead.HasDeathAnimation
    /// `swimming_flag` = a live owner's `HasFlag(Reserved1)`.
    pub fn has_death_animation(&self, swimming_flag: bool) -> bool {
        self.static_clip.is_some() || self.forward_clip.is_some() || (swimming_flag && self.swimming_clip.is_some())
    }
}

/// port: Rust.Ai.Gen2.State_Dead.KillOwner
pub fn kill_owner(env: &mut impl OwnerEnv) {
    env.kill();
}

impl MontageLoop {
    /// port: Rust.Ai.Gen2.State_AnimalMontage.OnStateEnter
    /// The base (no loop timer; `State_AnimalMontageLoop` overrides it).
    pub fn enter_once(&mut self, env: &mut impl AnimalEnv) -> Status {
        let clip = self.animation(env, crate::animal::states::GET_RANDOM);
        self.play(env, clip);
        Status::NONE
    }
}

/// What `State_Drift` reads: the clock, Random, the owner's `SwimmingNPC`.
pub trait DriftEnv {
    /// `Time.time`.
    fn time(&self) -> f32;
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    /// `swimmer.destination = swimmer.transform.position`; false = no `SwimmingNPC` component.
    fn hold_swimmer_here(&mut self) -> bool;
}

/// `JellyfishFSM.State_Drift`.
#[derive(Debug, Clone, PartialEq)]
pub struct Drift {
    pub duration: [f32; 2],
    pub end: TimeUntil,
}

impl Default for Drift {
    fn default() -> Self {
        Self { duration: [4.0, 12.0], end: TimeUntil::default() }
    }
}

impl Drift {
    /// port: Rust.Ai.Gen2.JellyfishFSM+State_Drift.OnStateEnter
    pub fn enter(&mut self, env: &mut impl DriftEnv) -> Status {
        if !env.hold_swimmer_here() {
            return Status::FAILURE;
        }
        let v = env.draw_range("JellyfishFSM+State_Drift.OnStateEnter", self.duration[0], self.duration[1]);
        self.end.set(env.time(), v);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.JellyfishFSM+State_Drift.OnStateUpdate
    pub fn update(&mut self, env: &mut impl DriftEnv) -> Status {
        if self.end.get(env.time()) <= 0.0 { Status::SUCCESS } else { Status::NONE }
    }
}
