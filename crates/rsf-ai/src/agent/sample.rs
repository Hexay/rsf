//! `RustNavMeshAgent`'s position queries: navmesh samples (with the physics ground resample),
//! reachability, the terrain-map checks and the physics ground trace.

use rsf_nav::NavMesh;

use super::{Agent, NavPath};
use super::burst::V3;
use super::env::{AgentEnv, GroundHit};

/// `SampleGroundPositionWithPhysics`' default `layerMask`.
pub const GROUND_LAYER_MASK: i32 = 1_503_731_969;

impl Agent {
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.CalculatePath(NavVector3,NavVector3,RustNavMeshPath)
    pub fn calculate_path_between(&self, nav: &NavMesh, from: V3, to: V3) -> Option<NavPath> {
        let p = nav.calculate_path(&mut 0, from, to, self.npc_doors())?;
        Some(NavPath { corners: p.corners, polys: p.polys, complete: !p.partial })
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SamplePositionInternal
    /// (position, nearestPolyRef); `nav` = `boundNavmesh`. The Unity branch has no poly (0).
    pub fn sample_position_internal(&self, nav: Option<&NavMesh>, p: V3, max: f32, gated: bool, env: &mut impl AgentEnv) -> Option<(V3, u64)> {
        if env.use_unity_navmesh() {
            let mask = env.unity_agent()?.area_mask();
            return env.unity_sample_position(p, max, mask).map(|(h, _)| (h, 0));
        }
        nav?.sample_position(p, [max; 3], gated, self.npc_doors())
    }

    /// `SamplePositionPoly` with its physics ground resample (path.rs's `sample_poly` flags it unported).
    pub fn sample_position_poly_full(&self, nav: Option<&NavMesh>, p: V3, max: f32, gated: bool, env: &mut impl AgentEnv) -> Option<(V3, u64)> {
        let hit = self.sample_position_internal(nav, p, max, gated, env)?;
        let floor = 1.0f32;
        if max > floor
            && (hit.0[1] - p[1]).abs() > floor
            && let (true, g) = self.sample_ground_position_with_physics(p, 3.5, 0.0, GROUND_LAYER_MASK, env)
            && let Some(again) = self.sample_position_internal(nav, g.point, floor, gated, env)
        {
            return Some(again);
        }
        Some(hit)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SamplePosition(NavVector3,NavHit&,Single,Boolean)
    pub fn sample_position_ns(&self, nav: Option<&NavMesh>, p: V3, max: f32, env: &mut impl AgentEnv) -> Option<V3> {
        self.sample_position_poly_full(nav, p, max, false, env).map(|h| h.0)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SamplePosition(Vector3,NavMeshHit&,Single,Boolean)
    pub fn sample_position_ws(&self, nav: Option<&NavMesh>, p: V3, max: f32, env: &mut impl AgentEnv) -> Option<V3> {
        let ns = self.world_to_nav_space(p, env);
        let h = self.sample_position_ns(nav, ns, max, env)?;
        Some(self.nav_to_world_space(h, env))
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsPositionOnNavmesh(NavVector3,NavHit&,Single)
    pub fn is_position_on_navmesh_ns(&self, nav: Option<&NavMesh>, p: V3, max: f32, env: &mut impl AgentEnv) -> Option<V3> {
        self.sample_position_ns(nav, p, max, env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsPositionOnNavmesh(Vector3,NavMeshHit&)
    pub fn is_position_on_navmesh_ws(&self, nav: Option<&NavMesh>, p: V3, env: &mut impl AgentEnv) -> Option<V3> {
        let ns = self.world_to_nav_space(p, env);
        let h = self.is_position_on_navmesh_ns(nav, ns, 2.0, env)?;
        Some(self.nav_to_world_space(h, env))
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SampleReachTarget
    pub fn sample_reach_target(&self, nav: Option<&NavMesh>, loc: V3, env: &mut impl AgentEnv) -> Option<V3> {
        let h = self.sample_position_ns(nav, loc, 2.0, env)?;
        let limit = if loc[1] - h[1] > 0.75 { 0.35 } else { 1.0 };
        (crate::math::distance_xz(h, loc) <= limit).then_some(h)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.HasStraightPathTo(NavVector3)
    pub fn has_straight_path_to_ns(&self, nav: Option<&NavMesh>, loc: V3, env: &mut impl AgentEnv) -> bool {
        let Some(h) = self.sample_reach_target(nav, loc, env) else { return false };
        // Raycast(NavVector3): from _nextPositionNS on currentPolyRef; a hit blocks
        nav.is_some_and(|n| !self.raycast_hits(n, h))
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.HasStraightPathTo(Vector3)
    pub fn has_straight_path_to_ws(&self, nav: Option<&NavMesh>, loc: V3, env: &mut impl AgentEnv) -> bool {
        let ns = self.world_to_nav_space(loc, env);
        self.has_straight_path_to_ns(nav, ns, env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SampleGroundPositionWithPhysics(Vector3,NavGroundHit&,Single,Single,Int32)
    pub fn sample_ground_position_with_physics_ws(&self, p: V3, max: f32, radius: f32, mask: i32, env: &impl AgentEnv) -> (bool, GroundHit) {
        self.sample_ground_position_with_physics(self.world_to_nav_space(p, env), max, radius, mask, env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SampleGroundPositionWithPhysics(NavVector3,NavGroundHit&,Single,Single,Int32)
    /// (hit, hitInfoNS): a miss reports the input point with an up normal.
    pub fn sample_ground_position_with_physics(&self, p: V3, max: f32, radius: f32, mask: i32, env: &impl AgentEnv) -> (bool, GroundHit) {
        let w = self.nav_to_world_space(p, env);
        let lift = radius * 1.5;
        let origin = [w[0], w[1] + lift, w[2]];
        let Some(h) = env.trace_down(origin, radius, max + lift, mask) else {
            return (false, GroundHit { point: p, normal: [0.0, 1.0, 0.0], distance: 0.0 });
        };
        let mut g = GroundHit { point: self.world_to_nav_space(h.point, env), normal: self.world_to_nav_direction(h.normal, env), distance: h.distance };
        if radius > 0.0 && g.distance <= 0.0 {
            g.point = p;
        }
        (true, g)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsPositionOnFavoredTerrain(Vector3)
    pub fn is_position_on_favored_terrain_ws(&self, p: V3, env: &impl AgentEnv) -> bool {
        self.is_position_at_topology_requirement_ws(p, self.ext.prefered_topology, env)
            && self.is_position_a_biome_requirement_ws(p, self.ext.prefered_biome, env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsPositionOnFavoredTerrain(NavVector3)
    pub fn is_position_on_favored_terrain_ns(&self, p: V3, env: &impl AgentEnv) -> bool {
        self.is_position_on_favored_terrain_ws(self.nav_to_world_space(p, env), env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsPositionAtTopologyRequirement(Vector3,Enum)
    pub fn is_position_at_topology_requirement_ws(&self, p: V3, mask: i32, env: &impl AgentEnv) -> bool {
        env.topology(p).is_some_and(|t| mask & t != 0)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsPositionAtTopologyRequirement(NavVector3,Enum)
    pub fn is_position_at_topology_requirement_ns(&self, p: V3, mask: i32, env: &impl AgentEnv) -> bool {
        self.is_position_at_topology_requirement_ws(self.nav_to_world_space(p, env), mask, env)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsPositionABiomeRequirement(Vector3,Enum)
    pub fn is_position_a_biome_requirement_ws(&self, p: V3, mask: i32, env: &impl AgentEnv) -> bool {
        mask == 0 || env.biome_max_type(p).is_some_and(|b| mask & b != 0)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsPositionASplatRequirement(Vector3,Enum)
    pub fn is_position_a_splat_requirement_ws(&self, p: V3, mask: i32, env: &impl AgentEnv) -> bool {
        mask == 0 || env.splat_max_type(p).is_some_and(|s| mask & s != 0)
    }
}
