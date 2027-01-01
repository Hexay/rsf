//! `Trans_IsNavmeshReady` over a brain host's bound agent: rsf-ai's `fsm::navready` port with
//! `AI.useUnityNavmesh` off (its default), so only `IsNavMeshBuilt && isOnNavMesh` is read.

use rsf_ai::agent::Agent;
use rsf_ai::fsm::navready::{AgentType, NavReady, NavReadyEnv};
use rsf_ai::math::V3;
use rsf_nav::NavMesh;

use super::host::Host;

impl Host {
    /// The guard, after a restore's recorded not-ready window (`Parts::nav_ready_at`).
    pub(super) fn navmesh_ready(&mut self) -> bool {
        if self.parts.nav_ready_at.is_some_and(|t| self.now < t) {
            return false;
        }
        let position = self.parts.agent.as_ref().map_or(self.pose.0, |a| a.position);
        BoundAgent { agent_type: AgentType::Animal, position, agent: self.parts.agent.as_mut(), nav: self.nav.as_ref(), ai_move: self.ai_move }.evaluate()
    }
}

/// A brain's agent and the navmesh it is bound to (None: no agent, or no navmesh built).
pub(crate) struct BoundAgent<'a> {
    pub agent_type: AgentType,
    pub position: V3,
    pub agent: Option<&'a mut Agent>,
    pub nav: Option<&'a NavMesh>,
    /// `crate::npc::ai_move` as the tick found it.
    pub ai_move: bool,
}

impl BoundAgent<'_> {
    pub(crate) fn evaluate(mut self) -> bool {
        NavReady::default().evaluate(&mut self)
    }
}

/// The Unity-navmesh members answer as on a build without one: the evaluation never reads them.
impl NavReadyEnv for BoundAgent<'_> {
    fn ai_move(&self) -> bool {
        self.ai_move
    }

    fn use_unity_navmesh(&self) -> bool {
        false
    }

    fn agent_type(&self) -> AgentType {
        self.agent_type
    }

    fn owner_position(&self) -> V3 {
        self.position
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
        self.agent.is_some() && self.nav.is_some_and(NavMesh::is_built)
    }

    fn is_on_navmesh(&mut self) -> bool {
        match (&mut self.agent, self.nav) {
            (Some(a), Some(nav)) => a.is_on_navmesh(nav),
            _ => false,
        }
    }
}
