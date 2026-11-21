//! Turrets: `FlameTurret` (a sweeping nozzle that flames whoever its trigger sees), `GunTrap`
//! (a shotgun trap firing at an unauthed player in its trigger), the small `AutoTurret` pieces not
//! ported in rsf-server's `autoturret/`, and the projectile helpers turret guns read. Triggers,
//! physics traces, damage and effects are the engine's ([`TurretEnv`]).

pub mod auto;
pub mod flame;
pub mod gun_trap;
#[cfg(test)]
mod tests;
mod trigger;
pub mod weapon;

pub use trigger::{CachedPrivilege, Hit, HitEntity, Occupant, check_trigger, get_cached_privilege};

use crate::env::Env;

/// `BaseEntity.Flags.Reserved4`: `Flag_Triggered`.
pub const TRIGGERED: i32 = 0x400;

/// What the flame turret and gun trap ports ask the engine besides [`Env`].
pub trait TurretEnv: Env {
    /// `Time.realtimeSinceStartup`
    fn realtime(&mut self) -> f32;
    /// `trigger.entityContents` in set order (`None`: null); a non-player entity is `None`.
    fn trigger_contents(&mut self, turret: u64) -> Option<Vec<Option<Occupant>>>;
    /// `((BaseEntity)priv).IsDestroyed`
    fn privilege_destroyed(&mut self, privilege: u64) -> bool;
    /// `GetPrivilege()` (net id).
    fn get_privilege(&mut self, turret: u64) -> Option<u64>;
    /// `IPrivilege.IsAuthed(player)`
    fn privilege_authed(&mut self, privilege: u64, player: u64) -> bool;
    /// `GamePhysics.TraceAll(new Ray(origin, dir), radius, hits, max, mask)` in hit order.
    fn trace_all(&mut self, origin: [f32; 3], dir: [f32; 3], radius: f32, max: f32, mask: i32) -> Vec<Hit>;
    /// `eyeTransform.position`
    fn eye_position(&mut self, turret: u64) -> [f32; 3];
    /// `transform.position`
    fn position(&mut self, turret: u64) -> [f32; 3];
    /// `OnFlagsChanged(old, flags)` + `SendNetworkUpdate` (a `SendNetworkUpdate` scope's end).
    fn flags_changed(&mut self, turret: u64, old: i32, flags: i32);
    fn send_network_update_immediate(&mut self, turret: u64);
    /// `Effect.server.Run(path, pos, normal)`
    fn run_effect(&mut self, path: &str, pos: [f32; 3], normal: [f32; 3]);
    /// The work queue's `ShouldAdd`: the base queue's test and `IsValid()`.
    fn queue_should_add(&mut self, turret: u64) -> bool;
    /// `UnityEngine.Random.Range(min, max)` (float).
    fn random_range(&mut self, min: f32, max: f32) -> f32;
    /// `UnityEngine.Random.Range(min, max)` (int, max exclusive).
    fn random_range_int(&mut self, min: i32, max: i32) -> i32;
}

/// A `StartSetFlags(SendNetworkUpdate)` scope setting one flag on `flags`.
pub(crate) fn set_flag_scoped(env: &mut dyn TurretEnv, id: u64, flags: &mut i32, flag: i32, on: bool) {
    let old = *flags;
    *flags = if on { old | flag } else { old & !flag };
    if *flags != old {
        env.flags_changed(id, old, *flags);
    }
}

/// `Vector3.normalized`: zero at or under 1e-5 magnitude.
pub(crate) fn normalized(v: [f32; 3]) -> [f32; 3] {
    // TODO(exact): Vector3.magnitude's Mono evaluation width (f32 sum here).
    let m = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if m > 1e-5 { v.map(|x| x / m) } else { [0.0; 3] }
}

pub(crate) fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    a.map(|x| x * s)
}
