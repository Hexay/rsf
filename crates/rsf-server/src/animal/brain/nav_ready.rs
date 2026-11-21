//! `Trans_IsNavmeshReady` over the animal brain host: rsf-ai's `fsm::navready` port with
//! `AI.useUnityNavmesh` off (its default), so only `IsNavMeshBuilt && isOnNavMesh` is read.

use rsf_ai::fsm::navready::{AgentType, NavReady, NavReadyEnv};
use rsf_ai::math::V3;

use super::host::Host;

impl Host {
    /// The guard, after a restore's recorded not-ready window (`Parts::nav_ready_at`).
    pub(super) fn navmesh_ready(&mut self) -> bool {
        if self.parts.nav_ready_at.is_some_and(|t| self.now < t) {
            return false;
        }
        NavReady::default().evaluate(self)
    }
}

/// The Unity-navmesh members answer as on a build without one: the evaluation never reads them.
impl NavReadyEnv for Host {
    fn ai_move(&self) -> bool {
        true
    }

    fn use_unity_navmesh(&self) -> bool {
        false
    }

    fn agent_type(&self) -> AgentType {
        AgentType::Animal
    }

    fn owner_position(&self) -> V3 {
        self.parts.agent.as_ref().map_or(self.pose.0, |a| a.position)
    }

    fn inside_deep_sea(&self, _p: V3) -> bool {
        false
    }

    fn parent_is_ghost_ship(&self) -> bool {
        false
    }

    fn deep_sea_island_navmesh(&mut self, _p: V3) -> Option<u64> {
        None
    }

    fn on_monument_topology(&self, _p: V3) -> bool {
        false
    }

    fn monument_navmesh_at(&mut self, _p: V3) -> Option<u64> {
        None
    }

    fn monument_navmesh_building(&self, _id: u64) -> bool {
        false
    }

    fn dynamic_navmesh_building(&self) -> Option<bool> {
        None
    }

    fn dungeon_nav_ready(&self) -> bool {
        true
    }

    fn sample_position(&mut self, _p: V3) -> bool {
        false
    }

    fn is_navmesh_built(&self) -> bool {
        self.parts.agent.is_some() && self.nav.is_some()
    }

    fn is_on_navmesh(&mut self) -> bool {
        match (&mut self.parts.agent, &self.nav) {
            (Some(a), Some(nav)) => a.is_on_navmesh(nav),
            _ => false,
        }
    }
}
