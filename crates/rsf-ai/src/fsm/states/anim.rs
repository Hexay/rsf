//! `State_PlayAnimationBase` and its clip players (`State_PlayAnimation`, `_RM`, `State_PlayAnimLoop`).

use super::{AnimEnv, AnimHandle, StateEnv};
use crate::agent::rotation::look_rotation_native;
use crate::fsm::Status;
use crate::math;

/// `State_PlayAnimationBase`'s fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayBase {
    pub face_target: bool,
    pub anim_state: Option<AnimHandle>,
}

impl PlayBase {
    /// port: Rust.Ai.Gen2.State_PlayAnimationBase.OnStateEnter
    pub fn enter(&mut self, e: &mut impl StateEnv) -> Status {
        if self.face_target
            && let Some(t) = e.find_target_position()
        {
            let mut f = math::sub(t, e.owner_position());
            f[1] = 0.0;
            if math::magnitude(f) > 0.001 {
                e.set_owner_rotation(look_rotation_native(f));
            }
        }
        Status::NONE
    }

    /// `OnStateUpdate` (ported in animal/critter_states.rs); `name` for the log.
    pub fn update(&self, e: &mut (impl StateEnv + AnimEnv), name: &str) -> Status {
        let Some(h) = self.anim_state else {
            if e.log_issues() {
                e.log_error(format!("[FSM] Animation state is null in state update {name}"));
            }
            return Status::FAILURE;
        };
        if e.is_playing(h) { Status::NONE } else { Status::SUCCESS }
    }

    /// `OnStateExit`.
    pub fn exit(&mut self, a: &mut impl AnimEnv) {
        a.stop(&mut self.anim_state, true);
    }
}

/// `State_PlayAnimation` (`animation` names a clip) / `State_PlayAnimationRM` (`rm`: it names a
/// `RootMotionData` asset).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayAnimation {
    pub base: PlayBase,
    pub animation: Option<String>,
    pub rm: bool,
}

impl PlayAnimation {
    /// port: Rust.Ai.Gen2.State_PlayAnimation.get_HasAnimation
    /// port: Rust.Ai.Gen2.State_PlayAnimationRM.HasAnimation
    /// TODO(exact): the RM override also needs `Animation.inPlaceAnimation != null`.
    pub fn has_animation(&self) -> bool {
        self.animation.is_some()
    }

    /// port: Rust.Ai.Gen2.State_PlayAnimationRM.GetAnimation
    pub fn get_animation(&self) -> Option<&str> {
        self.animation.as_deref()
    }

    /// port: Rust.Ai.Gen2.State_PlayAnimation.OnStateEnter
    /// port: Rust.Ai.Gen2.State_PlayAnimationRM.OnStateEnter
    pub fn enter(&mut self, e: &mut (impl StateEnv + AnimEnv)) -> Status {
        let r = self.base.enter(e);
        self.base.anim_state = match self.rm {
            true => e.play_rm(self.get_animation()),
            false => e.play(self.get_animation()),
        };
        r
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayAnimLoop {
    pub base: PlayBase,
    pub start: Option<String>,
    pub looping: Option<String>,
    pub stop: Option<String>,
    pub min_duration: f32,
    pub max_duration: f32,
    pub handover_fraction: f32,
    pub duration: f32,
}

impl Default for PlayAnimLoop {
    fn default() -> Self {
        Self { base: PlayBase::default(), start: None, looping: None, stop: None, min_duration: 7.0, max_duration: 14.0, handover_fraction: 0.8, duration: 0.0 }
    }
}

impl PlayAnimLoop {
    /// port: Rust.Ai.Gen2.State_PlayAnimLoop.HasAnimation
    pub fn has_animation(&self) -> bool {
        self.start.is_some() && self.looping.is_some() && self.stop.is_some()
    }

    /// port: Rust.Ai.Gen2.State_PlayAnimLoop.OnStateEnter
    pub fn enter(&mut self, e: &mut (impl StateEnv + AnimEnv)) -> Status {
        let r = self.base.enter(e);
        self.duration = e.range("Rust.Ai.Gen2.State_PlayAnimLoop.OnStateEnter", self.min_duration, self.max_duration);
        self.base.anim_state = e.play(self.start.as_deref());
        r
    }

    /// port: Rust.Ai.Gen2.State_PlayAnimLoop.ReadyToHandOver
    pub fn ready_to_hand_over(&self, a: &impl AnimEnv) -> bool {
        let Some(h) = self.base.anim_state.filter(|&h| a.is_playing(h)) else { return true };
        let len = a.anim_length(h);
        if len <= 0.0 {
            return true;
        }
        f64::from(a.elapsed(h)) >= f64::from(len) * f64::from(self.handover_fraction)
    }

    /// port: Rust.Ai.Gen2.State_PlayAnimLoop.OnStateUpdate
    pub fn update(&mut self, e: &mut (impl StateEnv + AnimEnv), dt: f32, name: &str) -> Status {
        if self.duration > 0.0 {
            self.duration -= dt;
            let next = if self.duration <= 0.0 {
                Some(self.stop.clone())
            } else if self.ready_to_hand_over(e) {
                Some(self.looping.clone())
            } else {
                None
            };
            if let Some(clip) = next {
                e.stop(&mut self.base.anim_state, false);
                self.base.anim_state = e.play(clip.as_deref());
            }
        }
        self.base.update(e, name)
    }
}
