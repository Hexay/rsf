//! The movement tick's state ([`Motion`]) and engine ([`MoveHost`]); the tick is `nav_move`.

use rsf_ai::math::V3;

use crate::navigator::AgentHost;

/// `BaseNavigator.maxStepUpDistance`.
pub const MAX_STEP_UP_DISTANCE: f32 = 1.7;
/// `BaseNavigator.baseNavMovementFrameInterval`.
pub const BASE_NAV_MOVEMENT_FRAME_INTERVAL: i32 = 2;
/// `BaseNavigator.stuckTriggerDuration`.
pub const STUCK_TRIGGER_DURATION: f32 = 10.0;
/// Base nav's step raycast / ground spherecast mask.
pub const BASE_NAV_MASK: i32 = 10_551_552;

/// `BaseNavigator.OverrideFacingDirectionMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Facing {
    #[default]
    None,
    Direction,
    Entity,
}

/// The fields the movement tick reads beyond [`Navigator`]'s.
#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    /// port: BaseNavigator.get_BaseEntity — the entity id.
    /// port: BaseNavigator.set_BaseEntity
    pub entity: Option<u64>,
    /// port: NPCPlayerNavigator.get_NPCPlayerEntity — `entity as NPCPlayer` at `Init`.
    /// port: NPCPlayerNavigator.set_NPCPlayerEntity
    pub npc_player_entity: Option<u64>,
    /// port: BaseNavigator.get_Agent — a host handle.
    /// port: BaseNavigator.set_Agent
    pub agent: Option<u64>,
    /// port: BaseNavigator.get_Path — an `AIMovePointPath` handle.
    /// port: BaseNavigator.set_Path
    pub path: Option<u64>,
    /// port: BaseNavigator.get_AStarGraph — a `BasePath` handle.
    /// port: BaseNavigator.set_AStarGraph
    pub astar_graph: Option<u64>,
    /// The navigator is an `NPCPlayerNavigator` (its overrides apply).
    pub npc_player: bool,
    pub can_navigate_mounted: bool,
    pub trigger_stuck_event: bool,
    pub stuck_distance: f32,
    /// `BaseNavigator.Speed`.
    pub speed: f32,
    pub low_health_speed_reduction_trigger_fraction: f32,
    pub low_health_max_speed_fraction: f32,
    pub swimming_speed_multiplier: f32,
    pub topology_preference: i32,
    pub topology_prevent: i32,
    pub facing: Facing,
    pub facing_entity: Option<u64>,
    pub override_facing_direction: bool,
    pub facing_direction_override: V3,
    pub frame_count: i32,
    pub accum_delta: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            entity: None,
            npc_player_entity: None,
            agent: None,
            path: None,
            astar_graph: None,
            npc_player: true,
            can_navigate_mounted: false,
            trigger_stuck_event: false,
            stuck_distance: 1.0,
            speed: 5.0,
            low_health_speed_reduction_trigger_fraction: 0.0,
            low_health_max_speed_fraction: 0.5,
            swimming_speed_multiplier: 0.25,
            // TerrainTopology.Enum.Forest | Forestside
            topology_preference: 0x20 | 0x40,
            topology_prevent: 0,
            facing: Facing::None,
            facing_entity: None,
            override_facing_direction: false,
            facing_direction_override: [0.0; 3],
            frame_count: 0,
            accum_delta: 0.0,
        }
    }
}

/// `NPCPlayerNavigator.TargetAimPositionOffset`'s view of a target; `None` from the host = Unity-null.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AimTarget {
    pub position: V3,
    pub is_player: bool,
    /// `IsSleeping() || IsWounded()` (players only).
    pub sleeping_or_wounded: bool,
    /// `eyes.position` (players with eyes only).
    pub eyes: Option<V3>,
    pub center: V3,
}

/// The entity, agent and physics the movement tick touches beyond [`AgentHost`].
pub trait MoveHost: AgentHost {
    /// `BaseEntity != null`.
    fn has_entity(&mut self) -> bool;
    fn is_alive(&mut self) -> bool;
    fn health_fraction(&mut self) -> f32;
    /// `ValidBounds.Test(BaseEntity, pos)`.
    fn valid_bounds(&mut self, pos: V3) -> bool;
    fn is_destroyed(&mut self) -> bool;
    fn kill(&mut self);
    fn debug_log(&mut self, msg: &str);
    fn server_position(&mut self) -> V3;
    fn set_server_position(&mut self, p: V3);
    /// `transform.localPosition`.
    fn local_position(&mut self) -> V3;
    /// `Agent.enabled && Agent.isOnOffMeshLink`'s second half.
    fn agent_is_on_off_mesh_link(&mut self) -> bool;
    /// `Agent.hasPath`.
    fn agent_has_path(&mut self) -> bool;
    /// `Agent.NavToWorldSpace(Agent.nextPosition + NavVector3.up * Agent.baseOffset)`.
    fn agent_next_position_ws(&mut self) -> V3;
    fn agent_destination_ws(&mut self) -> V3;
    fn agent_desired_velocity_ws(&mut self) -> V3;
    fn agent_speed(&mut self) -> f32;
    fn set_agent_speed(&mut self, v: f32);
    fn set_agent_acceleration(&mut self, v: f32);
    fn set_agent_angular_speed(&mut self, v: f32);
    /// `BaseNavigator.Init`'s `defaultAreaMask = 1 << NavMesh.GetAreaFromName(DefaultArea)`, its
    /// query filter and `path = new RustNavMeshPath()`.
    fn init_query_filter(&mut self, default_area: &str);
    /// `currentAStarPath`: None = null; else its nodes' `Peek` (None = an invalid node) and count.
    fn astar_peek(&mut self) -> Option<(Option<V3>, usize)>;
    /// `currentAStarPath.Pop()`; the count left.
    fn astar_pop(&mut self) -> usize;
    /// `Physics.Raycast(origin, dir, out _, max, mask)`.
    fn raycast(&mut self, origin: V3, dir: V3, max: f32, mask: i32) -> bool;
    /// `Physics.SphereCast(origin, r, dir, out hit, max, mask)`: `hit.point`.
    fn sphere_cast(&mut self, origin: V3, radius: f32, dir: V3, max: f32, mask: i32) -> Option<V3>;
    /// `HandleNavMeshLinkTraversal` (unported: Gen2 agents report no off-mesh links).
    // TODO(exact): port BaseNavigator.HandleNavMeshLinkTraversal* when a link-traversing agent exists
    fn nav_link_traversal(&mut self, delta: f32, move_to: &mut V3);
    /// `OnStuck` (BasePet: `Brain.LoadDefaultAIDesign()`).
    fn on_stuck(&mut self);
    /// `BaseNavigator.IsSwimming` override (base false).
    fn navigator_is_swimming(&mut self) -> bool {
        false
    }
    // NPCPlayerEntity's
    fn npc_is_wounded(&mut self) -> bool;
    fn npc_is_dormant(&mut self) -> bool;
    fn npc_sync_position(&mut self) -> bool;
    fn npc_is_mounted(&mut self) -> bool;
    fn npc_is_unity_null(&mut self) -> bool {
        false
    }
    /// `NPCPlayer.SetAimDirection`.
    fn set_aim_direction(&mut self, dir: V3);
    /// `eyes.BodyForward()` or `transform.forward` (no eyes).
    fn npc_body_forward(&mut self) -> V3;
    /// `eyes.position` or `transform.position` (no eyes).
    fn npc_eyes_position(&mut self) -> V3;
    fn aim_target(&mut self, id: u64) -> Option<AimTarget>;
}

