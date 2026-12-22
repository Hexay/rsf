//! What [`crate::navigator::Navigator`] asks the engine: the `RustNavMeshAgent` and the convars
//! SetDestination reads.

use rsf_ai::math::V3;

/// The `AI.*` / `AiManager.nav_disable` convars SetDestination reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavConvars {
    pub move_: bool,
    pub navthink: bool,
    pub use_unity_navmesh: bool,
    pub nav_disable: bool,
    pub sample_navmesh: bool,
    pub use_calculate_path: bool,
    pub set_destination_fallback: bool,
}

impl Default for NavConvars {
    fn default() -> Self {
        Self {
            move_: true,
            navthink: true,
            use_unity_navmesh: false,
            nav_disable: false,
            sample_navmesh: true,
            use_calculate_path: true,
            set_destination_fallback: true,
        }
    }
}

/// `RustNavMeshAgent` and the engine around it, as the navigator uses them.
pub trait AgentHost {
    fn time(&self) -> f32;
    /// `transform.position` of the navigator (= the entity's).
    fn position(&mut self) -> V3;
    fn set_position(&mut self, p: V3);
    fn is_on_navmesh(&mut self) -> bool;
    fn agent_enabled(&mut self) -> bool;
    /// `Agent.enabled = flag` (its OnEnable / OnDisable run).
    fn set_agent_enabled(&mut self, flag: bool);
    fn set_agent_stopped(&mut self, flag: bool);
    fn try_enable_internal_unity_agent(&mut self);
    fn is_active_and_enabled(&mut self) -> bool;
    /// `Agent.SamplePosition(pos, out hit, maxDistance)`: the hit position.
    fn sample_position(&mut self, pos: V3, max_distance: f32) -> Option<V3>;
    fn warp(&mut self, pos: V3);
    /// `RustNavMeshHelpers.CalculatePath(from, to, filter, path, npcDoors)`: None = false, else
    /// the path's status (0 = complete), the path kept for [`AgentHost::set_path`].
    fn calculate_path(&mut self, from: V3, to: V3, npc_doors: bool) -> Option<i32>;
    /// `Agent.SetPath` / `Agent.SetDestination`: on success they clear `isStopped`.
    fn set_path(&mut self) -> bool;
    fn agent_set_destination(&mut self, pos: V3) -> bool;
    fn npc_doors_will_open(&mut self) -> bool;
    fn set_avoidance_priority(&mut self, p: i32);
    /// `Random.Range(0, 21)`.
    fn range_int(&mut self, min: i32, max: i32) -> i32;
    fn is_swimming(&mut self) -> bool {
        false
    }
    /// `AStarGraph.GetClosestToPoint(p)`: the node and its `Position`; `None` without a graph.
    fn astar_closest(&mut self, _p: V3) -> Option<(usize, V3)> {
        None
    }
    /// `AStarPath.FindPath(start, goal, out path, out _)`: the path, start first.
    fn astar_find_path(&mut self, _start: usize, _goal: usize) -> Option<Vec<usize>> {
        None
    }
    /// A probe's view of the navigator's own nested calls (SetDestination's float overload,
    /// `UpdateIntervalElapsed`, `SetNavMeshEnabled`, `PlaceOnNavMesh`): vanilla's argument names.
    fn begin(&mut self, _f: &'static str, _args: &[(&'static str, Arg)]) {}
    fn end(&mut self, _ret: Option<bool>) {}
}

/// A traced call argument.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arg {
    B(bool),
    F(f32),
    V(V3),
    /// An `IAIPathNode`, by its `Position`.
    Node(V3),
}
