//! `RustNavMeshAgent`'s properties and nav↔world transforms (`useUnityNavmesh` branches through
//! [`AgentEnv`]'s Unity agent).

use rsf_nav::NavMesh;

use super::Agent;
use super::burst::V3;
use super::env::{AgentEnv, AgentFlag};

/// The prefab fields and per-agent state the unbatched path reads (not in [`super::Params`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ext {
    pub swim_speed: f32,
    pub swim_sprint_speed: f32,
    /// `desiredSwimDepth.Value`.
    pub desired_swim_depth: f32,
    /// `preferedTopology` / `preferedBiome` (`TerrainTopology.Enum` / `TerrainBiome.Enum` masks).
    pub prefered_topology: i32,
    pub prefered_biome: i32,
    /// `isScientist` (`baseEntity.Is<ScientistNPC2>`).
    pub is_scientist: bool,
    /// `(object)independantNavmesh != null`.
    pub independant: bool,
    pub has_pending_transform: bool,
    /// A scientist's `senses.GetEyeTransform().rotation * forward` for the coming tick, the host's.
    pub eye_forward: Option<super::V3>,
}

impl Agent {
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_hasPath
    pub fn has_path(&self, env: &mut impl AgentEnv) -> bool {
        if env.use_unity_navmesh() {
            return env.unity_agent().is_some_and(|a| a.has_path());
        }
        self.following
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_independantNavmesh — its non-null-ness; the mesh is the host's.
    pub fn independant_navmesh(&self) -> bool {
        self.ext.independant
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_independantNavmesh
    pub fn set_independant_navmesh(&mut self, on: bool, space: Option<super::space::NavSpace>) {
        self.ext.independant = on;
        self.space = space;
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_HasValidIndependantNavmesh
    pub fn has_valid_independant_navmesh(&self, env: &impl AgentEnv) -> bool {
        if env.use_unity_navmesh() {
            env.log_error("Trying to use new navmesh despite -useOldNavmesh being set on server boot.");
            return false;
        }
        self.ext.independant && env.independant_built()
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_IsNavMeshBuilt
    /// `nav` = the bound navmesh and its `IsBuilt()` (after the `TryBindNavmesh` an invalid one takes).
    pub fn is_navmesh_built(&mut self, nav: Option<(&NavMesh, bool)>, env: &impl AgentEnv) -> bool {
        if env.use_unity_navmesh() {
            env.log_error("Trying to use new navmesh despite -useOldNavmesh being set on server boot.");
            return false;
        }
        match nav {
            Some((n, built)) => {
                if !n.is_valid() {
                    self.try_bind(n);
                }
                built
            }
            None => false,
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_IsSwimming
    pub fn is_swimming(&self, env: &impl AgentEnv) -> bool {
        env.has_flag(AgentFlag::Swimming)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_IsSwimming
    pub fn set_is_swimming(&self, on: bool, env: &mut impl AgentEnv) {
        env.set_flag(AgentFlag::Swimming, on);
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_IsPaused — the null-source log omits the entity name.
    /// Unity-null sources drop out (`OnChange` on the transition; vanilla's call on a still-paused agent is a no-op).
    pub fn is_paused(&mut self, nav: &NavMesh, env: &mut impl AgentEnv) -> bool {
        if !self.paused {
            return false;
        }
        if env.live_pausing_sources() == Some(0) {
            if env.log_issues() {
                env.log_error("Removing null pausing source.");
            }
            self.paused = false;
            self.on_change(true, nav, env);
        }
        self.paused
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_speed
    pub fn set_speed(&mut self, v: f32, env: &mut impl AgentEnv) {
        self.desired = v;
        if env.use_unity_navmesh()
            && let Some(a) = env.unity_agent()
        {
            a.set_speed(v);
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_angularSpeed
    pub fn set_angular_speed(&mut self, v: f32, env: &mut impl AgentEnv) {
        self.p.angular_speed = v;
        if env.use_unity_navmesh()
            && let Some(a) = env.unity_agent()
        {
            a.set_angular_speed(v);
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_stoppingDistance
    pub fn set_stopping_distance(&mut self, v: f32, env: &mut impl AgentEnv) {
        self.p.stopping_distance = v;
        if env.use_unity_navmesh()
            && let Some(a) = env.unity_agent()
        {
            a.set_stopping_distance(v);
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_updatePosition
    pub fn set_update_position(&mut self, on: bool, env: &mut impl AgentEnv) {
        self.p.update_position = on;
        let unity_moves = self.p.let_unity_move;
        if env.use_unity_navmesh()
            && let Some(a) = env.unity_agent()
            && unity_moves
        {
            a.set_update_position(on);
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_updateRotation
    pub fn set_update_rotation(&mut self, on: bool, env: &mut impl AgentEnv) {
        self.p.update_rotation = on;
        let unity_moves = self.p.let_unity_move;
        if env.use_unity_navmesh()
            && let Some(a) = env.unity_agent()
            && unity_moves
        {
            a.set_update_rotation(on);
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_isStopped
    pub fn set_is_stopped(&mut self, on: bool, env: &mut impl AgentEnv) {
        self.stopped = on;
        let unity_moves = self.p.let_unity_move;
        if env.use_unity_navmesh()
            && let Some(a) = env.unity_agent()
            && unity_moves
        {
            a.set_is_stopped(on);
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_isOnOffMeshLink
    pub fn is_on_off_mesh_link(&self, env: &mut impl AgentEnv) -> bool {
        env.use_unity_navmesh() && env.unity_agent().is_some_and(|a| a.is_on_off_mesh_link())
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_destination
    pub fn destination_ns(&self, env: &mut impl AgentEnv) -> V3 {
        if env.use_unity_navmesh() {
            return env.unity_agent().map_or([0.0; 3], |a| a.destination());
        }
        self.destination_recast()
    }

    /// [`Agent::destination_ns`] with `AI.useUnityNavmesh` off.
    pub fn destination_recast(&self) -> V3 {
        if !self.following { self.next } else { self.path.destination() }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_destinationWS
    pub fn destination_ws(&self, env: &mut impl AgentEnv) -> V3 {
        let d = self.destination_ns(env);
        self.nav_to_world_space(d, env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_velocity
    pub fn velocity_ns(&self, env: &mut impl AgentEnv) -> V3 {
        if env.use_unity_navmesh() {
            return env.unity_agent().map_or([0.0; 3], |a| a.velocity());
        }
        self.velocity
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_desiredVelocity
    pub fn desired_velocity(&self, env: &mut impl AgentEnv) -> V3 {
        if env.use_unity_navmesh() {
            return env.unity_agent().map_or([0.0; 3], |a| a.desired_velocity());
        }
        self.velocity_ns(env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_desiredVelocityWS
    pub fn desired_velocity_ws(&self, env: &mut impl AgentEnv) -> V3 {
        let v = self.desired_velocity(env);
        self.nav_to_world_direction(v, env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_forward
    pub fn forward(&self, env: &impl AgentEnv) -> V3 {
        self.world_to_nav_direction(env.entity_forward(), env)
    }

    fn independant_space(&self, env: &impl AgentEnv) -> Option<&super::space::NavSpace> {
        if !self.ext.independant || !self.has_valid_independant_navmesh(env) {
            return None;
        }
        self.space.as_ref()
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.WorldToNavSpace
    pub fn world_to_nav_space(&self, p: V3, env: &impl AgentEnv) -> V3 {
        if env.use_unity_navmesh() {
            return env.unity_world_to_nav(p, false);
        }
        self.independant_space(env).map_or(p, |s| s.to_nav(p))
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.NavToWorldSpace
    pub fn nav_to_world_space(&self, p: V3, env: &impl AgentEnv) -> V3 {
        if env.use_unity_navmesh() {
            return env.unity_nav_to_world(p, false);
        }
        self.independant_space(env).map_or(p, |s| s.to_world(p))
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.NavToWorldDirection
    pub fn nav_to_world_direction(&self, d: V3, env: &impl AgentEnv) -> V3 {
        if env.use_unity_navmesh() {
            return env.unity_nav_to_world(d, true);
        }
        self.independant_space(env).map_or(d, |s| s.dir_to_world(d))
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.WorldToNavDirection
    pub fn world_to_nav_direction(&self, d: V3, env: &impl AgentEnv) -> V3 {
        if env.use_unity_navmesh() {
            return env.unity_world_to_nav(d, true);
        }
        self.independant_space(env).map_or(d, |s| s.dir_to_nav(d))
    }
}
