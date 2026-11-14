//! Inside-terrain: the time-sliced check that kills a player found below both terrain surfaces
//! (AntiHack.ValidateAgainstTerrain, AntiHack.cs:954).

use rsf_physics::game::GamePhysics;
use rsf_physics::layers::mask;
use rsf_physics::{PhysicsWorld, QueryFilter, Vec3, v3};

use crate::config::Config;
use crate::env::Env;
use crate::state::{AntiHackState, AntiHackType, Violation};

/// `TerrainMeta.SampleTerrainMeshHeight` (TerrainMeta.cs:146): the collider's surface under `p`.
// TODO: vanilla reads TerrainData.GetInterpolatedHeight; we drop a ray on the collider heightfield.
pub fn terrain_mesh_height(world: &PhysicsWorld, p: Vec3) -> Option<f32> {
    let top = v3(p.x, 1000.0, p.z);
    world
        .raycast(top, -Vec3::UP, 2000.0, &QueryFilter::mask(mask::TERRAIN))
        .map(|h| h.point.y)
}

/// port: AntiHack.TestInsideTerrain(Vector3) (AntiHack.cs:1019).
pub fn test_inside_terrain(cfg: &Config, world: &PhysicsWorld, env: &dyn Env, pos: Vec3) -> bool {
    if world.terrain().is_none() {
        return false;
    }
    let padding = cfg.terrain_padding;
    if pos.y > world.terrain_height(pos.x, pos.z) - padding {
        return false;
    }
    match terrain_mesh_height(world, pos) {
        Some(h) if pos.y <= h - padding => !env.terrain_ignore(pos),
        _ => false,
    }
}

/// The outcome of one terrain check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainVerdict {
    /// None: OnPlayerViolation cancelled it (the kill still applies, as vanilla's flag is set first).
    pub violation: Option<Violation>,
    /// `terrain_kill`: `Hurt(1000, Suicide)`.
    pub kill: bool,
}

/// Whether `frame` is this player's terrain slice (AntiHack.cs:958-964).
pub fn terrain_due(cfg: &Config, frame: u64, net_id: u64) -> bool {
    let slice = cfg.terrain_timeslice.max(1) as u64;
    cfg.terrain_protection > 0 && frame % slice == net_id % slice
}

impl AntiHackState {
    /// port: AntiHack.ValidateAgainstTerrain (AntiHack.cs:954) for one due, non-ignored player
    /// at `pos` (feet; mounted seats add `terrain_vehicle_seat_padding` first, IsInsideTerrain :1005).
    pub fn terrain_check(
        &mut self,
        cfg: &Config,
        game: &GamePhysics,
        env: &dyn Env,
        pos: Vec3,
        now: f32,
    ) -> Option<TerrainVerdict> {
        if !test_inside_terrain(cfg, game.world, env, pos) {
            // TODO: terrain_check_geometry (IsInsideMesh: back-face ray up) — off by default.
            return None;
        }
        let violation = self.add_violation(env, AntiHackType::InsideTerrain, cfg.terrain_penalty, None, now);
        Some(TerrainVerdict {
            violation,
            kill: cfg.terrain_kill,
        })
    }
}
