//! `Buoyancy`'s wake and priority switch, `BaseBoat`'s drift delay and save. The body and the
//! network's connection grid are the engine's ([`MarineEnv`]).

use crate::entity::EntityEnv;
use crate::math::{V3, sub};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Priority {
    #[default]
    High,
    Low,
}

pub trait MarineEnv: EntityEnv {
    /// `forEntity.BuoyancyWake()` (`None`: no `forEntity`).
    fn buoyancy_wake(&mut self, ent: u64) -> Option<bool>;
    /// `rigidBody != null`
    fn has_body(&mut self, ent: u64) -> bool;
    /// `rigidBody.WakeUp()`
    fn wake_up(&mut self, ent: u64);
    /// `Buoyancy.enabled = true`
    fn enable_buoyancy(&mut self, ent: u64);
    /// `transform.TransformPoint(local)`
    fn transform_point(&mut self, ent: u64, local: V3) -> V3;
    /// `rigidBody.position`
    fn body_position(&mut self, ent: u64) -> V3;
    /// `rigidBody.rotation = Quaternion.LookRotation(forward, Vector3.up)`
    fn set_body_look_rotation(&mut self, ent: u64, forward: V3);
    /// `rigidBody.linearVelocity = angularVelocity = Vector3.zero`
    fn zero_body_velocity(&mut self, ent: u64);
}

/// port: Buoyancy.Wake()
pub fn buoyancy_wake(env: &mut dyn MarineEnv, ent: u64) {
    if env.buoyancy_wake(ent) != Some(true) && env.has_body(ent) {
        env.wake_up(ent);
    }
    env.enable_buoyancy(ent);
}

/// port: Buoyancy.LowPriorityCheck(Boolean) — `range`: `Server.lowPriorityBuoyancyRange`.
pub fn low_priority_check(env: &mut dyn MarineEnv, ent: u64, priority: &mut Priority, force_high_priority: bool, range: f32) {
    let old = *priority;
    let next = if force_high_priority {
        Priority::High
    } else {
        let position = env.position(ent);
        let p = if env.has_close_connections(position, range) { Priority::High } else { Priority::Low };
        if p == Priority::Low && p != old {
            let mut v = env.transform_point(ent, [0.0, 0.0, 2.0]);
            v[1] = position[1];
            let bp = env.body_position(ent);
            let dir = crate::math::normalized(sub(v, bp));
            env.set_body_look_rotation(ent, dir);
        }
        p
    };
    if next != old {
        env.zero_body_velocity(ent);
        *priority = next;
    }
}

/// port: Kayak.LowPriorityCheck() — `buoyancy.LowPriorityCheck(AnyMounted())`.
pub fn kayak_low_priority_check(env: &mut dyn MarineEnv, ent: u64, priority: &mut Priority, range: f32) {
    let mounted = env.any_mounted(ent);
    low_priority_check(env, ent, priority, mounted, range);
}

/// port: BaseBoat.Load(LoadInfo) — past `base.Load`: `baseBoat.shoreDriftTimerValue` into
/// `shoreDriftTimer` (a `TimeSince`: its origin).
pub fn boat_load(now: f32, shore_drift_timer_origin: &mut f32, shore_drift_timer_value: Option<f32>) {
    if let Some(v) = shore_drift_timer_value {
        *shore_drift_timer_origin = now - v;
    }
}

/// port: BaseBoat.DriftDelayed()
pub fn drift_delayed(realtime: f32, drift_delayed_until: f32) -> bool {
    realtime < drift_delayed_until
}

/// port: BaseBoat.Save(SaveInfo) — `baseBoat.shoreDriftTimerValue`: `shoreDriftTimer.PassedSince(cachedTime)`.
pub fn boat_save(shore_drift_timer_origin: f32, cached_time: f32) -> f32 {
    // TODO(exact): TimeSince.PassedSince's definition (Facepunch.System) is not in the decompile; read as `t - origin`.
    cached_time - shore_drift_timer_origin
}
