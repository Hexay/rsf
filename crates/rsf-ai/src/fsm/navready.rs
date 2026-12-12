//! `Trans_IsNavmeshReady`: the agent's navmesh is built (and, on Unity navmesh, the monument or
//! dynamic mesh it stands on has finished building).

use crate::math::V3;

/// `BaseNavigator.GetNavMeshAgentID("Humanoid" | "Animal")`, as the agent's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentType {
    Humanoid,
    Animal,
    Other,
}

pub trait NavReadyEnv {
    /// `AI.move`, `AI.useUnityNavmesh`.
    fn ai_move(&self) -> bool;
    fn use_unity_navmesh(&self) -> bool;
    fn agent_type(&self) -> AgentType;
    fn owner_position(&self) -> V3;
    fn inside_deep_sea(&self, p: V3) -> bool;
    fn parent_is_ghost_ship(&self) -> bool;
    /// `Vis.Entities(p, 10, mask 8454145)`'s first `DeepSeaIsland`'s monumentNavMesh id.
    fn deep_sea_island_navmesh(&mut self, p: V3) -> Option<u64>;
    /// `TopologyMap` and `Path` exist and `GetTopology(p, 1024)` (monument topology).
    fn on_monument_topology(&self, p: V3) -> bool;
    /// The first of `TerrainMeta.Path.Monuments` with a `MonumentNavMesh` whose bounds hold `p`.
    fn monument_navmesh_at(&mut self, p: V3) -> Option<u64>;
    fn monument_navmesh_building(&self, id: u64) -> bool;
    /// `DynamicNavMesh` singleton: None = absent, Some(building).
    fn dynamic_navmesh_building(&self) -> Option<bool>;
    fn dungeon_nav_ready(&self) -> bool;
    /// `Agent.SamplePosition(WorldToNavSpace(p), out _, 2)`.
    fn sample_position(&mut self, p: V3) -> bool;
    fn is_navmesh_built(&self) -> bool;
    /// `Agent.isOnNavMesh` (it binds the agent when unbound).
    fn is_on_navmesh(&mut self) -> bool;
}

/// The guard's `cachedMonumentNavMesh`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NavReady {
    pub cached_monument_navmesh: Option<u64>,
}

impl NavReady {
    /// port: Rust.Ai.Gen2.Trans_IsNavmeshReady.OnStateEnter
    pub fn on_state_enter(&mut self, e: &mut impl NavReadyEnv) {
        if !e.use_unity_navmesh() || e.agent_type() != AgentType::Humanoid {
            return;
        }
        let p = e.owner_position();
        if e.inside_deep_sea(p) {
            if !e.parent_is_ghost_ship() {
                self.cached_monument_navmesh = e.deep_sea_island_navmesh(p);
            }
        } else if e.on_monument_topology(p)
            && let Some(m) = e.monument_navmesh_at(p)
        {
            self.cached_monument_navmesh = Some(m);
        }
    }

    /// port: Rust.Ai.Gen2.Trans_IsNavmeshReady.EvaluateInternal
    pub fn evaluate(&self, e: &mut impl NavReadyEnv) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.Trans_IsNavmeshReady.EvaluateInternal");
        if !e.ai_move() {
            return false;
        }
        if !e.use_unity_navmesh() {
            return e.is_navmesh_built() && e.is_on_navmesh();
        }
        match e.agent_type() {
            AgentType::Animal => {
                if e.dynamic_navmesh_building().is_none_or(|b| b) {
                    return false;
                }
            }
            AgentType::Humanoid => {
                if self.cached_monument_navmesh.is_some_and(|m| e.monument_navmesh_building(m)) {
                    return false;
                }
                if e.parent_is_ghost_ship() {
                    return true;
                }
                if !e.dungeon_nav_ready() {
                    return false;
                }
            }
            AgentType::Other => {}
        }
        let p = e.owner_position();
        e.sample_position(p)
    }
}
