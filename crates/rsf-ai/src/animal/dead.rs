//! `State_Dead`: the death clip and when the corpse drops (a type without one is killed then).
//! Not ported: stats/achievements, the corpse's loot.

use super::env::{AnimalEnv, MontageId};
use crate::fsm::Status;
use crate::math;
use crate::montage::Clip;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dead {
    /// The clips' `inPlaceAnimation` (None: no such `RootMotionData`).
    pub static_clip: Option<Clip>,
    pub forward_clip: Option<Clip>,
    pub swimming_clip: Option<Clip>,
    pub ragdoll_below: f32,
    /// `ai.defaultInterpolationDelay`.
    pub interp: f32,
    /// `peacefulNaturalDeath`, `peacefulDeathSettleTime`: an `INaturalDeathPose` owner's only.
    pub peaceful: bool,
    pub settle: f32,
    /// `State_ScientistDead.DeathEffect`'s path.
    pub effect: Option<String>,
    pub anim: Option<MontageId>,
}

/// `ai.defaultInterpolationDelay`'s default.
pub const INTERP: f32 = 0.1;

/// `RustNavMeshAgent.Speeds.Run`.
const RUN: i32 = 3;

/// `max(0, seconds) + ai.defaultInterpolationDelay`.
fn delayed(seconds: f32, interp: f32) -> f32 {
    (f64::from(0f32.max(seconds)) + f64::from(interp)) as f32
}

impl Dead {
    /// port: Rust.Ai.Gen2.State_Dead.OnStateEnter
    pub fn enter(&mut self, env: &mut impl AnimalEnv) -> Status {
        self.play_death_anim(env);
        Status::NONE
    }

    /// `PlayDeathAnim`'s clip. `ahead`: running, no HitInfo, or hit along its forward; `swimming`:
    /// an agent that can swim and does.
    pub fn clip(&self, ahead: bool, swimming: bool) -> Option<&Clip> {
        let (s, f) = (self.static_clip.as_ref(), self.forward_clip.as_ref());
        let clip = if ahead { f.or(s) } else { s.or(f) };
        self.swimming_clip.as_ref().filter(|_| swimming).or(clip)
    }

    /// The delay of `PlayDeathAnim`'s Invoke once `clip` plays.
    pub fn wait(&self, clip: &Clip) -> f32 {
        delayed(clip.length - self.ragdoll_below, self.interp)
    }

    /// `OnStateEnter`'s Invoke delay when an `INaturalDeathPose` owner dies without a clip;
    /// `None`: its clip plays. `natural`: no HitInfo; `posed`: `IsHoldingPose`.
    pub fn pose_wait(&self, natural: bool, posed: bool) -> Option<f32> {
        ((natural && self.peaceful) || posed).then(|| delayed(if natural { self.settle } else { 0.0 }, self.interp))
    }

    /// port: Rust.Ai.Gen2.State_Dead.PlayDeathAnim
    fn play_death_anim(&mut self, env: &mut impl AnimalEnv) {
        let hit = env.death_hit();
        let ahead = env.agent_speed() > env.gait_speed(RUN) || hit.is_none_or(|n| math::dot(n, env.forward()) >= 0.0);
        let swimming = self.swimming_clip.is_some() && env.can_swim() && env.swimming();
        let Some(c) = self.clip(ahead, swimming).cloned() else { return env.start_ragdoll() };
        self.anim = Some(env.play_root_motion(&c));
        env.invoke_ragdoll(self.wait(&c));
    }

    /// port: Rust.Ai.Gen2.State_Dead.OnStateExit
    pub fn exit(&mut self, env: &mut impl AnimalEnv) {
        if let Some(a) = self.anim.take() {
            env.stop_montage(a, false);
        }
    }
}
