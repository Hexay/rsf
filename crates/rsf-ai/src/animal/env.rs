//! What the ported state bodies read from or do to the world (`AnimalEnv`): the agent, the
//! navmesh, terrain, the montage player and the entity. The server answers it from its world;
//! the life oracle from vanilla's nested records (`life::env`).

use crate::agent::DestParams;
use crate::agent::burst::Quat;
use crate::math::V3;
use crate::montage::Clip;

/// `RustNavMeshAgent.Speeds`.
pub type Gait = i32;

/// `State_Roam.WaterAvoidance`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WaterAvoidance {
    #[default]
    None,
    Prefer,
    Avoid,
    Refuse,
}

impl WaterAvoidance {
    pub fn from_i64(v: i64) -> Self {
        match v {
            1 => Self::Prefer,
            2 => Self::Avoid,
            3 => Self::Refuse,
            _ => Self::None,
        }
    }
}

/// A montage the env plays (`RootMotionPlayer.PlayServerState`), by the env's own handle.
pub type MontageId = u32;

pub trait AnimalEnv {
    /// `Time.timeAsDouble`.
    fn now(&self) -> f64;
    /// `Random.Range(min, max)` in vanilla method `site` (`Type.Method`, rsf-server's rand sites).
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    /// `Random.Range(int, int)`.
    fn draw_int(&mut self, site: &'static str, min: i32, max: i32) -> i32;
    /// `Random.value`.
    fn draw_value(&mut self, site: &'static str) -> f32;
    /// Whether the recording has calls of `site` (rsf-server `rand::recorded`).
    fn recorded(&mut self, _site: &'static str) -> bool {
        false
    }
    /// `Owner.transform.position`.
    fn position(&mut self) -> V3;

    /// `State_Roam.Reset`: `Senses.ClearTarget`, `Blackboard.Clear`, the undisturbed heal.
    fn roam_reset(&mut self);
    /// `Agent.nextPosition` (nav space = world space off independent navmeshes).
    fn nav_position(&mut self) -> V3;
    /// `RustNavmesh.FindDonutPointsInCircle` from the agent (`SampleConnectedPositions` after its
    /// angle draw); None = no bound navmesh or the query failed.
    fn donut_points(&mut self, center: V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<V3>>;
    /// `Eqs.SamplePositionsIn(Multi)DonutShape`'s list after its `Environment.TickCount` shuffle.
    fn shuffled(&mut self, points: Vec<V3>) -> Option<Vec<V3>>;
    fn favored_terrain(&mut self, p: V3) -> bool;
    /// `WaterLevel.GetOverallWaterDepth(p, false, false, owner)`.
    fn water_depth(&mut self, p: V3) -> f32;
    /// `Agent.SamplePosition(p, out hit, max)`.
    fn sample_position(&mut self, p: V3, max_distance: f32) -> Option<V3>;
    fn can_swim(&mut self) -> bool;
    /// `Agent.IsInWater`.
    fn in_water(&mut self, p: V3) -> bool;
    /// `Agent.SetDestinationWithParams(p, autoBraking, gait, acceleration, deceleration, null,
    /// null, stoppingDistance)`.
    fn set_destination(&mut self, p: V3, auto_braking: bool, d: DestParams) -> bool;
    /// `Agent.SetSpeedRatio(ratio, min, max)`.
    fn set_speed_ratio(&mut self, ratio: f32, min: Gait, max: Gait);
    fn has_path(&mut self) -> bool;
    fn reset_path(&mut self);

    /// `RootMotionPlayer.PlayServerAndTakeFromPool(clip, speed, pauseAgent)`.
    fn play_montage(&mut self, clip: &Clip, speed: f32, pause_agent: bool) -> MontageId;
    /// `PlayServerState.isPlaying`.
    fn montage_playing(&mut self, id: MontageId) -> bool;
    /// `StopServerAndReturnToPool(ref state, interrupt)`.
    fn stop_montage(&mut self, id: MontageId, interrupt: bool);

    /// `Senses.FindTarget`.
    fn find_target(&mut self) -> Option<u64>;
    /// `Senses.FindTargetPosition` (nav space = world space).
    fn find_target_position(&mut self) -> Option<V3>;
    /// `Senses.ClearTarget`.
    fn clear_target(&mut self);
    /// `Owner.Invoke(DoDamage, delay)` (None: `DoDamage` at once) / `CancelInvoke(DoDamage)`.
    fn invoke_bite(&mut self, delay: Option<f32>);
    fn cancel_bite(&mut self);

    /// `Owner.transform.rotation`.
    fn rotation(&mut self) -> Quat;
    fn set_rotation(&mut self, q: Quat);
    /// `Agent.angularSpeed`.
    fn angular_speed(&mut self) -> f32;

    /// The killing `HitInfo.attackNormal`; None = died of natural causes (no hit).
    fn death_hit(&mut self) -> Option<V3>;
    /// `Agent.speed` (the desired speed).
    fn agent_speed(&mut self) -> f32;
    fn gait_speed(&mut self, gait: Gait) -> f32;
    /// `Owner.transform.forward`.
    fn forward(&mut self) -> V3;
    /// `Agent.IsSwimming`.
    fn swimming(&mut self) -> bool;
    /// `PlayServerAndTakeFromPool(RootMotionData)`; `clip` = its `inPlaceAnimation`.
    fn play_root_motion(&mut self, clip: &Clip) -> MontageId;
    /// `Owner.Invoke(StartRagdoll, delay)` / `StartRagdoll()` now.
    fn invoke_ragdoll(&mut self, delay: f32);
    fn start_ragdoll(&mut self);
}
