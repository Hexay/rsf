//! The agent's engine side for `RustNavMeshAgent.SampleGroundPositionWithPhysics` on a predator
//! (`GamePhysics.TraceRealm` over the `Physics` its lend cloned, predator_tick.rs `lend`) and for
//! the root-motion tick's `Agent.Move` (montage.rs `root_motion_tick`, no physics). The ground
//! sample reads only `use_unity_navmesh`, `independant_built`, `log_error` and `trace_down`; the
//! rest answer as ours' agents run (no Unity agent, no independent navmesh, no batch).

use rsf_ai::agent::env::{AgentEnv, AgentFlag, RayHit, UnityNavAgent, WaterInfo};
use rsf_ai::math::V3;
use rsf_physics::v3;

use crate::physics::Physics;

pub(super) struct GroundEnv<'a> {
    pub physics: Option<&'a Physics>,
    /// `Time.deltaTime`.
    pub dt: f32,
    /// The owner's `transform.forward`.
    pub forward: V3,
    /// A swimmer's water (agent_side.rs).
    pub wet: Option<super::agent_side::Wet<'a>>,
}

impl<'a> GroundEnv<'a> {
    pub fn dry(physics: Option<&'a Physics>, dt: f32) -> Self {
        Self { physics, dt, forward: [0.0, 0.0, 1.0], wet: None }
    }
}

impl AgentEnv for GroundEnv<'_> {
    /// `AI.useUnityNavmesh` (ConVar/AI.cs:274): only `-useOldNavmesh` sets it.
    fn use_unity_navmesh(&self) -> bool {
        false
    }

    fn log_issues(&self) -> bool {
        false
    }

    fn batch_path_following(&self) -> bool {
        false
    }

    fn batch_transforms(&self) -> bool {
        false
    }

    fn log_error(&self, message: &str) {
        tracing::warn!("RustNavigation: {message}");
    }

    fn unity_log_error(&self, message: &str) {
        tracing::warn!("{message}");
    }

    fn delta_time(&self) -> f32 {
        self.dt
    }

    fn unity_agent(&mut self) -> Option<&mut dyn UnityNavAgent> {
        None
    }

    fn unity_sample_position(&self, _: V3, _: f32, _: i32) -> Option<(V3, V3)> {
        None
    }

    fn unity_world_to_nav(&self, p: V3, _: bool) -> V3 {
        p
    }

    fn unity_nav_to_world(&self, p: V3, _: bool) -> V3 {
        p
    }

    fn has_flag(&self, f: AgentFlag) -> bool {
        f == AgentFlag::Swimming && self.wet.as_ref().is_some_and(|w| w.swimming())
    }

    fn set_flag(&mut self, f: AgentFlag, on: bool) {
        if f == AgentFlag::Swimming && let Some(w) = &mut self.wet {
            w.set_swimming(on);
        }
    }

    fn owner_turned(&mut self, forward: V3) {
        self.forward = forward;
    }

    fn has_parent(&self) -> bool {
        false
    }

    fn entity_position(&self) -> V3 {
        [0.0; 3]
    }

    fn entity_forward(&self) -> V3 {
        self.forward
    }

    /// Ours' animals are on the world navmesh (`Agent::new`, no `IndependantNavmesh`).
    fn independant_built(&self) -> bool {
        false
    }

    fn topology(&self, _: V3) -> Option<i32> {
        None
    }

    fn biome_max_type(&self, _: V3) -> Option<i32> {
        None
    }

    fn splat_max_type(&self, _: V3) -> Option<i32> {
        None
    }

    fn water_info(&self, p: V3) -> WaterInfo {
        self.wet.as_ref().map_or_else(WaterInfo::default, |w| w.info(p))
    }

    fn water_depth(&self, p: V3) -> f32 {
        self.water_info(p).current_depth
    }

    /// `GamePhysics.TraceRealm(Server, new Ray(origin, Vector3.down), radius, out hit, max, mask,
    /// QueryTriggerInteraction.Ignore)`: game_port.rs `trace_realm` on the lent physics.
    fn trace_down(&self, origin: V3, radius: f32, max_distance: f32, layer_mask: i32) -> Option<RayHit> {
        let o = v3(origin[0], origin[1], origin[2]);
        let h = self.physics?.game().trace(o, v3(0.0, -1.0, 0.0), radius, max_distance, layer_mask, None)?;
        Some(RayHit { point: [h.point.x, h.point.y, h.point.z], normal: [h.normal.x, h.normal.y, h.normal.z], distance: h.distance })
    }

    fn try_open_doors_near(&mut self, _: V3) -> bool {
        false
    }

    fn live_pausing_sources(&self) -> Option<usize> {
        None
    }
}
