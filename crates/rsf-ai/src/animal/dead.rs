//! `State_Dead` for an animal with a corpse prefab: the death clip and when the corpse drops.
//! Not ported: the natural-death pose (`INaturalDeathPose`), stats/achievements, the corpse's loot.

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
    pub anim: Option<MontageId>,
}

/// `RustNavMeshAgent.Speeds.Run`.
const RUN: i32 = 3;

impl Dead {
    /// port: Rust.Ai.Gen2.State_Dead.OnStateEnter
    pub fn enter(&mut self, env: &mut impl AnimalEnv) -> Status {
        self.play_death_anim(env);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_Dead.PlayDeathAnim
    fn play_death_anim(&mut self, env: &mut impl AnimalEnv) {
        let hit = env.death_hit();
        let ahead = env.agent_speed() > env.gait_speed(RUN) || hit.is_none_or(|n| math::dot(n, env.forward()) >= 0.0);
        let (s, f) = (self.static_clip.as_ref(), self.forward_clip.as_ref());
        let mut clip = if ahead { f.or(s) } else { s.or(f) };
        if self.swimming_clip.is_some() && env.can_swim() && env.swimming() {
            clip = self.swimming_clip.as_ref();
        }
        let Some(c) = clip.cloned() else { return env.start_ragdoll() };
        self.anim = Some(env.play_root_motion(&c));
        let w = f64::from;
        env.invoke_ragdoll((w(0f32.max(c.length - self.ragdoll_below)) + w(self.interp)) as f32);
    }

    /// port: Rust.Ai.Gen2.State_Dead.OnStateExit
    pub fn exit(&mut self, env: &mut impl AnimalEnv) {
        if let Some(a) = self.anim.take() {
            env.stop_montage(a, false);
        }
    }
}
