//! `RustNavMeshAgent` without Unity's navmesh (`AI.useUnityNavmesh` off): a native Detour
//! corridor per agent (rsf-nav, vanilla's own libRustNative), path planning, the per-frame path
//! following (the batched Burst job: `burst`), pause/warp. World space = nav space (no independent
//! navmeshes). Not ported: the unbatched Mono path (swimmers, door openers, scientists), swimming,
//! the physics ground resample in `SamplePositionPoly` (docs/server/AI.md § Locomotion boundary).

pub mod batch;
mod bind;
pub mod burst;
pub mod env;
pub mod moves;
mod path;
pub mod props;
pub mod rotation;
mod sample;
mod shift;
pub mod space;
mod swim;
pub mod tick;
pub mod view;

pub use path::DestParams;
pub use sample::GROUND_LAYER_MASK;

use rsf_nav::NavMesh;
use rsf_nav::corridor::{Corridor, MovementQuery};

use crate::math::{self, V3};
use burst::Quat;

/// `RustNavMeshAgent.Speeds` (Sneak … FullSprint).
pub type Gait = i32;

/// The prefab's serialized agent fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Params {
    pub speeds: [f32; 6],
    pub acceleration: f32,
    pub deceleration: f32,
    pub emergency_deceleration: f32,
    pub angular_speed: f32,
    pub max_turn_radius: f32,
    pub base_offset: f32,
    /// The prefab's `_desiredSpeed`: the agent moves at it before the first `speed` write.
    pub desired_speed: f32,
    pub can_steer: bool,
    /// `letUnityMoveAgentIfPossible`: Gen1 NPCs' agents; no steering, Unity-style braking.
    pub let_unity_move: bool,
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_agentTypeRadius — its lazy `_agentTypeRadius` cache, filled at load.
    /// The agent type's NavMesh settings radius, 0.5 if unset (the host resolves `GetSettingsByID`).
    pub agent_type_radius: f32,
    pub can_swim: bool,
    pub can_open_doors: bool,
    pub minimum_gait: Gait,
    pub stopping_distance: f32,
    pub update_position: bool,
    pub update_rotation: bool,
    pub npc_doors_open_for_entity: bool,
    /// `desiredSwimDepth`'s default (`ResettableFloat`).
    pub desired_swim_depth: f32,
}

/// `RustNavMeshPath`.
#[derive(Debug, Clone, Default)]
pub struct NavPath {
    pub corners: Vec<V3>,
    pub polys: Vec<u64>,
    pub complete: bool,
}

impl NavPath {
    /// port: Rust.Ai.Gen2.RustNavMeshPath.GetPathLength
    pub fn length(&self) -> f32 {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshPath.GetPathLength");
        self.corners.windows(2).fold(0.0, |l, c| l + math::distance(c[0], c[1]))
    }

    /// port: Rust.Ai.Gen2.RustNavMeshPath.GetDestinationNS
    pub fn destination(&self) -> V3 {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshPath.GetDestinationNS");
        self.corners.last().copied().unwrap_or_default()
    }

    /// port: Rust.Ai.Gen2.RustNavMeshPath.Reset
    /// `status = PathInvalid` (= not complete); `unityPath` isn't modelled.
    pub fn reset(&mut self) {
        self.corners.clear();
        self.complete = false;
        self.polys.clear();
    }

    /// port: Rust.Ai.Gen2.RustNavMeshPath.CopyFrom
    pub fn copy_from(&mut self, other: &NavPath) {
        self.corners.clone_from(&other.corners);
        self.complete = other.complete;
        self.polys.clone_from(&other.polys);
    }
}

pub struct Agent {
    pub p: Params,
    corridor: Corridor,
    query: MovementQuery,
    /// `_nextPositionNS`.
    pub next: V3,
    prev: V3,
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_AgentTransform
    /// The owner's transform (position, rotation).
    pub position: V3,
    pub rotation: Quat,
    /// `currentSpeed`.
    pub speed: f32,
    damp: f32,
    /// `_desiredSpeed` (`speed`).
    pub desired: f32,
    acceleration: f32,
    deceleration: f32,
    auto_braking: bool,
    /// `followingPath` (`hasPath`).
    pub following: bool,
    path: NavPath,
    corners: Vec<V3>,
    tail: f32,
    last_is_end: bool,
    dirty: bool,
    last_pull: V3,
    last_pull_time: f32,
    seen_tiles: i32,
    anchor_data: i32,
    stamp: u32,
    last_npc_doors: bool,
    pending_optimize: Option<V3>,
    stopping_override: f32,
    last_full_plan: f32,
    deviation: f32,
    /// `cachedSteeringForwardNS` when `hasCachedSteeringForward`.
    cached_forward: Option<V3>,
    stopped: bool,
    pub velocity: V3,
    pub gait_penalty: i32,
    /// `pausingSources` (only the root-motion player pauses these agents).
    pub paused: bool,
    /// The first unported branch this agent took (the oracle fails the life on it).
    pub unported: Option<&'static str>,
    /// A moving independent navmesh's nav space (None: nav = world); the host refreshes its
    /// current matrices before each tick.
    pub space: Option<space::NavSpace>,
    /// `overrideDirectionWS`.
    pub override_dir: Option<V3>,
    /// The host resolves anchor-loss rebinds (bind.rs); `rebind_pending` = one is due.
    pub defer_rebind: bool,
    pub rebind_pending: bool,
    /// `lastValidPath` (SetPath's corners).
    pub last_valid_path: Vec<V3>,
    pub ext: props::Ext,
    /// A swimmer's world sync is due ([`Agent::settle`]).
    unsynced: bool,
}

impl Agent {
    /// The steering corners and the path's corners (diagnostics).
    pub fn corners(&self) -> (&[V3], &[V3]) {
        (&self.corners, &self.path.corners)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.OnEnable
    /// Spawned at `position`/`rotation`, bound to `nav` (`TryBindNavmesh`).
    pub fn new(nav: &NavMesh, p: Params, position: V3, rotation: Quat) -> Self {
        Self::new_in(nav, p, position, rotation, None)
    }

    /// [`Agent::new`] on a moving independent navmesh's nav `space`.
    pub fn new_in(nav: &NavMesh, p: Params, position: V3, rotation: Quat, space: Option<space::NavSpace>) -> Self {
        let mut a = Self {
            corridor: nav.create_corridor(),
            query: nav.create_movement_query(),
            next: position,
            prev: position,
            position,
            rotation,
            speed: 0.0,
            damp: 0.0,
            desired: p.desired_speed,
            acceleration: p.acceleration,
            deceleration: p.deceleration,
            auto_braking: true,
            following: false,
            path: NavPath::default(),
            corners: Vec::new(),
            tail: 0.0,
            last_is_end: false,
            dirty: true,
            last_pull: [0.0; 3],
            last_pull_time: 0.0,
            seen_tiles: -1,
            anchor_data: -1,
            stamp: 0,
            last_npc_doors: false,
            pending_optimize: None,
            stopping_override: -1.0,
            last_full_plan: f32::NEG_INFINITY,
            deviation: 0.0,
            cached_forward: None,
            stopped: false,
            velocity: [0.0; 3],
            gait_penalty: 0,
            paused: false,
            unported: None,
            space,
            override_dir: None,
            defer_rebind: false,
            rebind_pending: false,
            last_valid_path: Vec::new(),
            ext: props::Ext { desired_swim_depth: p.desired_swim_depth, ..Default::default() },
            unsynced: false,
            p,
        };
        a.try_bind(nav);
        a.prev = a.next;
        a.sync_world();
        a
    }

    fn unported(&mut self, what: &'static str) {
        self.unported.get_or_insert(what);
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_npcDoorsWillOpen
    pub fn npc_doors(&self) -> bool {
        self.p.can_open_doors || self.p.npc_doors_open_for_entity
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_currentPolyRef — the corridor always exists here.
    pub fn current_poly(&self) -> u64 {
        self.corridor.first_poly()
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_nextPosition — the new-navmesh branch (`useUnityNavmesh` is a boot flag, off here).
    /// `WorldToNavSpace` through `space`, the bound independent navmesh's (the host binds only a built one).
    pub fn next_position(&self) -> V3 {
        if self.current_poly() != 0 { self.next } else { space::to_nav(self.space.as_ref(), self.position) }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.ResetPath
    pub fn reset_path(&mut self) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.ResetPath");
        self.path = NavPath::default();
        self.following = false;
        self.corners.clear();
        self.dirty = true;
        self.last_is_end = false;
        self.pending_optimize = None;
        self.anchor(self.current_poly(), self.next);
        self.auto_braking = true;
        self.desired = 0.0;
        if !self.p.let_unity_move {
            self.acceleration = self.p.acceleration;
            self.deceleration = self.p.deceleration;
        }
        self.deviation = 0.0;
        self.stopping_override = -1.0;
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_isOnNavMesh — the new-navmesh branch; `nav` = the bound mesh.
    pub fn is_on_navmesh(&mut self, nav: &NavMesh) -> bool {
        let poly = self.current_poly();
        if poly == 0 {
            self.try_bind(nav);
        } else if nav.is_valid_poly(poly) {
            return true;
        }
        self.sample(nav, self.next, 2.0).is_some()
    }

    /// `isStopped`'s setter: a plain flag (no pause, no path reset); `SetPath` clears it.
    pub fn set_stopped(&mut self, on: bool) {
        self.stopped = on;
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.Pause
    pub fn pause(&mut self) {
        if !self.paused {
            self.paused = true;
            self.reset_path();
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.Unpause
    /// Re-projects onto the navmesh at the transform (`Warp`); a swimmer's is [`Agent::unpause_swimmer`].
    pub fn unpause(&mut self, nav: &NavMesh) {
        if self.paused {
            self.paused = false;
            self.warp(nav, self.position);
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.Warp(NavVector3)
    pub fn warp(&mut self, nav: &NavMesh, pos: V3) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.Warp");
        let Some((h, poly)) = self.sample_poly(nav, pos, 1.0, false) else { return false };
        self.next = h;
        self.anchor(poly, h);
        self.reset_path();
        self.sync_world();
        true
    }

    /// A restored agent's `currentSpeed` and its SmoothDamp `dampVelocity` (vanilla's, recorded).
    pub fn set_current_speed(&mut self, speed: f32, damp: f32) {
        self.speed = speed;
        self.damp = damp;
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SetGait
    pub fn set_gait(&mut self, gait: Gait) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.SetGait");
        let g = rsf_unity::mathf::clamp_int(gait - self.gait_penalty, self.p.minimum_gait, 5);
        self.desired = self.p.speeds[g as usize];
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SetSpeedRatio
    pub fn set_speed_ratio(&mut self, ratio: f32, min: Gait, max: Gait) {
        self.set_speed_ratio_offset(ratio, min, max, 0);
    }

    /// `SetSpeedRatio` with its `offset` (added before the clamp).
    pub fn set_speed_ratio_offset(&mut self, ratio: f32, min: Gait, max: Gait, offset: i32) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.SetSpeedRatio");
        let g = rsf_unity::mathf::floor_to_int(math::lerp(min as f32, max as f32, ratio));
        self.set_gait(rsf_unity::mathf::clamp_int(g + offset, min, max));
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_currentStoppingDistance
    pub fn stopping(&self) -> f32 {
        if self.stopping_override >= 0.0 { self.stopping_override } else { self.p.stopping_distance }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.RestingDistance
    pub fn resting(&self, stopping: f32) -> f32 {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.RestingDistance");
        if self.steers() { self.p.max_turn_radius.max(stopping) } else { stopping }
    }

    /// `!letUnityMoveAgentIfPossible && canSteer`.
    fn steers(&self) -> bool {
        self.p.can_steer && !self.p.let_unity_move
    }
}
