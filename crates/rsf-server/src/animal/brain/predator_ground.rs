//! The agent's engine side for `RustNavMeshAgent.SampleGroundPositionWithPhysics` on a predator
//! (`GamePhysics.TraceRealm` over the `Physics` its lend cloned, predator_tick.rs `lend`) and for
//! the root-motion tick's `Agent.Move` (montage.rs `root_motion_tick`, no physics). The ground
//! sample reads only `use_unity_navmesh`, `independant_built`, `log_error` and `trace_down`; the
//! rest answer as ours' agents run (no Unity agent, no independent navmesh, no batch). A swimmer's
//! `Tick` (host.rs `agent_tick`) adds [`Water`]: the water lookup and the owner's flags.

use rsf_ai::agent::env::{AgentEnv, AgentFlag, RayHit, UnityNavAgent, WaterInfo};
use rsf_ai::math::V3;
use rsf_physics::vanilla::Bounds;
use rsf_physics::{Vec3, v3};

use crate::base::flags::{RESERVED1, RESERVED2};
use crate::physics::Physics;
use crate::world::HeightMap;
use crate::world::layers::TerrainLayers;
use crate::world::water_level_port::{self as water, WaterQueries};

pub(super) struct GroundEnv<'a> {
    pub physics: Option<&'a Physics>,
    /// `Time.deltaTime`.
    pub dt: f32,
    pub water: Option<Water<'a>>,
}

/// The owner's side of a swimmer's move.
pub(super) struct Water<'a> {
    pub layers: Option<&'a TerrainLayers>,
    pub heights: Option<&'a HeightMap>,
    /// `base.transform.position` as the move starts.
    pub position: V3,
    /// The owner's `BaseEntity.flags`, this tick's writes applied (host.rs `entity_flags`).
    pub flags: &'a mut i32,
    /// host.rs `flags`: the networked writes the tick flushes.
    pub changes: &'a mut Vec<(i32, bool)>,
}

impl WaterQueries for Water<'_> {
    fn water_level(&self, pos: Vec3, _waves: bool) -> f32 {
        self.layers.map_or(crate::world::height::TERRAIN_Y, |l| l.water_level(pos.x, pos.z))
    }

    fn terrain_height(&self, pos: Vec3) -> Option<f32> {
        self.heights.map(|h| h.height(pos.x, pos.z))
    }

    fn volumes_at(&self, _: Vec3, _: Option<u64>) -> water::WaterInfo {
        water::WaterInfo::default()
    }

    fn volumes_in(&self, _: &Bounds, _: Option<u64>) -> water::WaterInfo {
        water::WaterInfo::default()
    }

    fn volumes_along(&self, _: Vec3, _: Vec3, _: f32, _: Option<u64>) -> water::WaterInfo {
        water::WaterInfo::default()
    }

    // TODO(exact): WaterSystem.Collision.GetIgnore (water-excluding volumes) is unported
    fn ignore_at(&self, _: Vec3) -> bool {
        false
    }

    fn ignore_in(&self, _: &Bounds) -> bool {
        false
    }

    fn ignore_along(&self, _: Vec3, _: Vec3, _: f32) -> bool {
        false
    }
}

fn bit(f: AgentFlag) -> i32 {
    match f {
        AgentFlag::Swimming => RESERVED1,
        AgentFlag::Jumping => RESERVED2,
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
        self.water.as_ref().is_some_and(|w| *w.flags & bit(f) != 0)
    }

    /// `StartSetFlags(SendNetworkUpdate).Set(f, on)`: a write only when it changes the flag.
    fn set_flag(&mut self, f: AgentFlag, on: bool) {
        let Some(w) = &mut self.water else { return };
        let b = bit(f);
        if (*w.flags & b != 0) != on {
            *w.flags = if on { *w.flags | b } else { *w.flags & !b };
            w.changes.push((b, on));
        }
    }

    fn has_parent(&self) -> bool {
        false
    }

    fn entity_position(&self) -> V3 {
        self.water.as_ref().map_or([0.0; 3], |w| w.position)
    }

    fn entity_forward(&self) -> V3 {
        [0.0, 0.0, 1.0]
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

    /// `WaterLevel.GetWaterInfo(p, waves: false, volumes: false)`.
    fn water_info(&self, p: V3) -> WaterInfo {
        let Some(w) = &self.water else { return WaterInfo::default() };
        let i = water::get_water_info(w, v3(p[0], p[1], p[2]), false, false, None);
        WaterInfo { current_depth: i.current_depth, surface_level: i.surface_level, terrain_height: i.terrain_height }
    }

    fn water_depth(&self, _: V3) -> f32 {
        0.0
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
