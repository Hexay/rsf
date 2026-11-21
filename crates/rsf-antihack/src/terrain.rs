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

/// A position `TestInsideTerrain` found inside: its height and both surfaces' under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InsideTerrain {
    pub y: f32,
    pub mesh_height: f32,
    pub height: f32,
}

impl InsideTerrain {
    /// The `Debug.Log` line vanilla prints for every inside hit (floats as Mono's G7).
    pub fn log_line(&self) -> String {
        let g = rsf_vectors::cs_format::single;
        format!("player pos: {} meshHeight:{} terrainHeight: {}", g(self.y), g(self.mesh_height), g(self.height))
    }
}

/// port: AntiHack.TestInsideTerrain(Vector3) (AntiHack.cs:1019): `Some` = inside; the caller
/// prints its `log_line`.
pub fn test_inside_terrain(cfg: &Config, world: &PhysicsWorld, env: &dyn Env, pos: Vec3) -> Option<InsideTerrain> {
    world.terrain()?;
    let padding = cfg.terrain_padding;
    let height = world.terrain_height(pos.x, pos.z);
    if pos.y > height - padding {
        return None;
    }
    let mesh_height = terrain_mesh_height(world, pos).filter(|h| pos.y <= h - padding)?;
    (!env.terrain_ignore(pos)).then_some(InsideTerrain {
        y: pos.y,
        mesh_height,
        height,
    })
}

/// The outcome of one terrain check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainVerdict {
    pub inside: InsideTerrain,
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
        // TODO: terrain_check_geometry (IsInsideMesh: back-face ray up) — off by default.
        let inside = test_inside_terrain(cfg, game.world, env, pos)?;
        let violation = self.add_violation(env, AntiHackType::InsideTerrain, cfg.terrain_penalty, None, now);
        Some(TerrainVerdict {
            inside,
            violation,
            kill: cfg.terrain_kill,
        })
    }
}
