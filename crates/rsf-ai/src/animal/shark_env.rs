//! What `SimpleShark` reads and drives in the world: its transform, the water level, physics,
//! players and invokes.

use crate::math::V3;

/// `SimpleShark.forceSurfaceAmount` / `disable` (server vars).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SharkConvars {
    pub force_surface_amount: f32,
    pub disable: bool,
}

/// A `Physics.SphereCast` hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CastHit {
    pub point: V3,
    pub normal: V3,
    pub distance: f32,
}

pub trait SharkEnv {
    fn convars(&self) -> SharkConvars;
    fn is_server(&self) -> bool;
    /// `Time.realtimeSinceStartup` / `Time.deltaTime`.
    fn realtime(&self) -> f32;
    fn delta_time(&self) -> f32;
    /// `transform.position` / `rotation` (x, y, z, w) and their setters.
    fn position(&mut self) -> V3;
    fn set_position(&mut self, p: V3);
    fn rotation(&mut self) -> [f32; 4];
    fn set_rotation(&mut self, q: [f32; 4]);
    /// `WaterLevel.GetWaterAndTerrainSurface(p, false, false)` (water, terrain) /
    /// `WaterLevel.GetWaterSurface(p, false, false)`.
    fn water_and_terrain_surface(&mut self, p: V3) -> (f32, f32);
    fn water_surface(&mut self, p: V3) -> f32;
    fn sphere_cast(&mut self, origin: V3, radius: f32, dir: V3, max_distance: f32, mask: i32) -> Option<CastHit>;
    /// `BasePathFinder.GetPointOnCircle` (rsf_npc's port; a crate cycle keeps it out of here).
    fn point_on_circle(&self, center: V3, radius: f32, degrees: f32) -> V3;
    /// `UnityEngine.Random.Range(min, max)` (float) at `site`.
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    fn has_close_connections(&mut self, p: V3, radius: f32) -> bool;
    /// `Query.Server.GetPlayersInSphereFast` (≤ 64) with `isClient`.
    fn players_in_sphere_fast(&mut self, p: V3, radius: f32) -> Vec<(u64, bool)>;
    /// `SimpleShark.ValidTarget` (ignore lists, the line-of-sight ray, mounts, `WaterLevel.Test`).
    fn valid_target(&mut self, player: u64) -> bool;
    /// `player.eyes.position`; None = the player is Unity-null.
    fn player_eyes(&mut self, player: u64) -> Option<V3>;
    fn player_center_point(&mut self, player: u64) -> V3;
    /// `player.Hurt(amount, DamageType.Bite, this)` + `Effect.server.Run(bloodCloud, pos, forward)`.
    fn bite(&mut self, player: u64, amount: f32);
    fn blood_cloud(&mut self, pos: V3);
    fn health_fraction(&mut self) -> f32;
    fn restore_health(&mut self);
    /// `IsInvoking(KillMessage)` / `Invoke(KillMessage, delay)`.
    fn is_invoking_kill(&mut self) -> bool;
    fn invoke_kill(&mut self, delay: f32);
    /// `InvokeRandomized(CheckSleepState, 0, 1, 0.5)`.
    fn invoke_sleep_checks(&mut self);
    fn set_flag_networked(&mut self, flag: u32, value: bool);
}
