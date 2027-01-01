//! `AgentEnv`: what `RustNavMeshAgent` reads or calls outside its own state and navmesh: the AI
//! convars, its entity's flags and parent, the independent navmesh it is on, terrain maps, water,
//! physics, NPC doors and (`AI.useUnityNavmesh`) Unity's NavMeshAgent.

use super::burst::V3;

/// `WaterLevel.GetWaterInfo(pos, waves: false, volumes: false)`'s fields the agent reads.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaterInfo {
    pub current_depth: f32,
    pub surface_level: f32,
    pub terrain_height: f32,
}

/// `GamePhysics.TraceRealm(Server, …)`'s hit (world space).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RayHit {
    pub point: V3,
    pub normal: V3,
    pub distance: f32,
}

/// `NavGroundHit` (nav space).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GroundHit {
    pub point: V3,
    pub normal: V3,
    pub distance: f32,
}

/// `BaseEntity.Flags` the agent sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentFlag {
    /// `Reserved1`: `IsSwimming`.
    Swimming,
    /// `Reserved2`: `IsJumping`.
    Jumping,
}

/// Unity's `NavMeshAgent` (`AI.useUnityNavmesh` only; `TryGetAgent` found one).
pub trait UnityNavAgent {
    fn enabled(&self) -> bool;
    fn set_enabled(&mut self, on: bool);
    fn is_on_navmesh(&self) -> bool;
    fn has_path(&self) -> bool;
    fn is_on_off_mesh_link(&self) -> bool;
    fn next_position(&self) -> V3;
    fn velocity(&self) -> V3;
    fn desired_velocity(&self) -> V3;
    fn destination(&self) -> V3;
    fn area_mask(&self) -> i32;
    fn move_by(&mut self, delta: V3);
    fn set_speed(&mut self, v: f32);
    fn set_angular_speed(&mut self, v: f32);
    fn set_stopping_distance(&mut self, v: f32);
    fn set_update_position(&mut self, on: bool);
    fn set_update_rotation(&mut self, on: bool);
    fn set_is_stopped(&mut self, on: bool);
}

pub trait AgentEnv {
    /// `AI.useUnityNavmesh`, `AI.logIssues`, `AI.batch_navmesh_pathfollowing`, `AI.batch_navmesh_transforms`.
    fn use_unity_navmesh(&self) -> bool;
    fn log_issues(&self) -> bool;
    fn batch_path_following(&self) -> bool;
    fn batch_transforms(&self) -> bool;
    /// `RustNavigation.LogError` (adds the prefix) and `Debug.LogError`.
    fn log_error(&self, message: &str);
    fn unity_log_error(&self, message: &str);
    /// `UnityEngine.Time.deltaTime`.
    fn delta_time(&self) -> f32;
    /// `TryGetAgent` (logs as it does when none).
    fn unity_agent(&mut self) -> Option<&mut dyn UnityNavAgent>;
    /// `NavMesh.SamplePosition` / `NavMesh.Raycast` over `areaMask` (Unity navmesh): (position, normal).
    fn unity_sample_position(&self, p: V3, max_distance: f32, area_mask: i32) -> Option<(V3, V3)>;
    /// `baseEntity.WorldToNavMeshSpace` / `NavMeshToWorldSpace` (`MultiplyPoint3x4`, `MultiplyVector`).
    fn unity_world_to_nav(&self, p: V3, direction: bool) -> V3;
    fn unity_nav_to_world(&self, p: V3, direction: bool) -> V3;
    /// `baseEntity.HasFlag` / `StartSetFlags(SendNetworkUpdate).Set`.
    fn has_flag(&self, f: AgentFlag) -> bool;
    fn set_flag(&mut self, f: AgentFlag, on: bool);
    /// `baseEntity.GetParentEntity() != null`; `baseEntity.transform.position` / `.forward`.
    fn has_parent(&self) -> bool;
    fn entity_position(&self) -> V3;
    fn entity_forward(&self) -> V3;
    /// The agent turned its owner mid-tick: what `entity_forward` answers from here on.
    fn owner_turned(&mut self, _forward: V3) {}
    /// `independantNavmesh.Navmesh != null && .IsBuilt()` (the host's `IndependantNavmesh`).
    fn independant_built(&self) -> bool;
    /// `TerrainMeta.TopologyMap.GetTopology`, `BiomeMap.GetBiomeMaxType`, `SplatMap.GetSplatMaxType`;
    /// `None` without that map.
    fn topology(&self, p: V3) -> Option<i32>;
    fn biome_max_type(&self, p: V3) -> Option<i32>;
    fn splat_max_type(&self, p: V3) -> Option<i32>;
    /// `WaterLevel.GetWaterInfo` / `GetWaterDepth` (waves and volumes off).
    fn water_info(&self, p: V3) -> WaterInfo;
    fn water_depth(&self, p: V3) -> f32;
    /// `GamePhysics.TraceRealm(Server, new Ray(origin, down), radius, out hit, maxDistance, mask, Ignore)`.
    fn trace_down(&self, origin: V3, radius: f32, max_distance: f32, layer_mask: i32) -> Option<RayHit>;
    /// `NPCDoorTriggerBox.AllDoors.GetNeighboors(pos)`, OR of each `TryOpenDoorFor(baseEntity)`.
    fn try_open_doors_near(&mut self, p: V3) -> bool;
    /// `pausingSources`' `IsUnityNull` sweep: the sources still alive (the host owns them).
    fn live_pausing_sources(&self) -> Option<usize>;
}
