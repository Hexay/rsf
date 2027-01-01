//! Shared-species `State_*` ports as plain structs over [`StateEnv`] / [`AnimEnv`]; a host's
//! `Host::enter/update/exit` dispatches to them.

pub mod anim;
pub mod attack;
pub mod circle;
pub mod croc;
pub mod croc_prey;
pub mod fire;
pub mod food;
pub mod generic;
pub mod hunt_env;
pub mod movers;
pub mod predator;
pub mod reachable;
pub mod react;
pub mod unreachable;

/// `RustNavMeshAgent.Speeds`.
pub mod gait {
    pub const SNEAK: i32 = 0;
    pub const WALK: i32 = 1;
    pub const JOG: i32 = 2;
    pub const RUN: i32 = 3;
    pub const FULL_SPRINT: i32 = 5;
}

use crate::agent::Gait;
use crate::math::V3;

/// What a state reads and drives: `Senses`, the agent, the owner's transform and invokes.
pub trait StateEnv {
    /// `Senses.TrySetTarget(entity)` (a payload's entity).
    fn try_set_target(&mut self, id: u64) -> bool;
    fn find_target(&mut self) -> Option<u64>;
    fn find_target_position(&mut self) -> Option<V3>;
    fn position(&self, id: u64) -> V3;
    fn owner_position(&self) -> V3;
    fn set_owner_rotation(&mut self, q: [f32; 4]);
    /// `UnityEngine.Random.Range(min, max)` / `.value`, drawn at `site`.
    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    fn value(&mut self, site: &'static str) -> f32;
    fn agent_reset_path(&mut self);
    /// `Agent.Raycast(p, out _)`: true = blocked.
    fn agent_raycast(&mut self, p: V3) -> bool;
    /// `Agent.SetDestinationWithParams(WorldToNavSpace(p), autoBraking, speed, …, deviation, …)`
    /// (the other parameters null).
    fn agent_set_destination(&mut self, p: V3, auto_braking: bool, speed: Option<Gait>, deviation: Option<f32>) -> bool;
    /// `Agent.SetSpeedRatio(ratio, min, max, indexOffset)`.
    fn agent_set_speed_ratio(&mut self, ratio: f32, min: Gait, max: Gait, offset: i32);
    /// `Owner.Invoke(action, delay)` / `CancelInvoke(action)`; `action` is the method's name.
    fn invoke(&mut self, action: &'static str, delay: f32);
    fn cancel_invoke(&mut self, action: &'static str);
    fn log_issues(&self) -> bool;
    fn log_error(&mut self, msg: String);
}

/// A `RootMotionPlayer.PlayServerState` handle.
pub type AnimHandle = u32;

/// `RootMotionPlayer`'s server play API.
pub trait AnimEnv {
    /// `PlayServerAndTakeFromPool(clip)`; None for a null clip.
    fn play(&mut self, clip: Option<&str>) -> Option<AnimHandle>;
    /// `PlayServerAndTakeFromPool(rmData)` of the `RootMotionData` asset named `rm`; None for a null one.
    fn play_rm(&mut self, rm: Option<&str>) -> Option<AnimHandle>;
    fn is_playing(&self, h: AnimHandle) -> bool;
    fn anim_length(&self, h: AnimHandle) -> f32;
    fn elapsed(&self, h: AnimHandle) -> f32;
    /// `StopServerAndReturnToPool(ref h, interrupt)` (default interrupt true); clears `h`.
    fn stop(&mut self, h: &mut Option<AnimHandle>, interrupt: bool);
}

/// `RustNavMeshAgent.Speeds.Sprint`.
pub const SPRINT: Gait = 4;
