//! `Buoyancy`'s sleep/wake state machine, submerged-state drag swap and small getters
//! (Buoyancy.cs:126-360, 425-487, 726-733, 873-881). The point forces (`BuoyancyFixedUpdate`,
//! the batched jobs) are not ported; `Wake`/`LowPriorityCheck` are `marine`.

use crate::marine::{MarineEnv, Priority, buoyancy_wake};

/// `DefaultWaterImpact()`.
pub const DEFAULT_WATER_IMPACT: &str = "assets/bundled/prefabs/fx/impacts/physics/water-enter-exit.prefab";

/// A `Buoyancy` component's fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Buoyancy {
    pub ent: u64,
    /// `base.enabled`.
    pub enabled: bool,
    pub buoyancy_scale: f32,
    pub required_submerged_fraction: f32,
    pub use_underwater_drag: bool,
    pub underwater_drag: f32,
    pub submerged_fraction: f32,
    pub time_in_water: f32,
    pub time_out_of_water: f32,
    pub priority: Priority,
    pub has_local_players: bool,
    pub had_local_players: bool,
    pub default_drag: f32,
    pub default_angular_drag: f32,
    /// `pointData.Length`.
    pub point_data: usize,
    /// `points.Length`.
    pub points: usize,
    pub inited_point_arrays: bool,
    /// Length of the five per-point arrays `InitPointArrays` makes.
    pub point_arrays: usize,
}

impl Default for Buoyancy {
    fn default() -> Self {
        Self {
            ent: 0,
            enabled: true,
            buoyancy_scale: 1.0,
            required_submerged_fraction: 0.5,
            use_underwater_drag: false,
            underwater_drag: 2.0,
            submerged_fraction: 0.0,
            time_in_water: 0.0,
            time_out_of_water: 0.0,
            priority: Priority::High,
            has_local_players: false,
            had_local_players: false,
            default_drag: 0.0,
            default_angular_drag: 0.0,
            point_data: 0,
            points: 0,
            inited_point_arrays: false,
            point_arrays: 0,
        }
    }
}

/// The deferred calls `CheckSleepState` makes (`Invoke(…, 0f)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deferred {
    Sleep,
    Wake,
}

pub trait BuoyancyEnv: MarineEnv {
    /// `forEntity.BuoyancySleep(inWater)` (`None`: no `forEntity`).
    fn buoyancy_sleep(&mut self, ent: u64, in_water: bool) -> Option<bool>;
    /// `rigidBody.Sleep()`
    fn body_sleep(&mut self, ent: u64);
    /// `Buoyancy.enabled = false`
    fn disable_buoyancy(&mut self, ent: u64);
    /// `(rigidBody.IsSleeping(), rigidBody.isKinematic)`; `None`: no transform or body.
    fn body_sleep_state(&mut self, ent: u64) -> Option<(bool, bool)>;
    /// `forVehicle.IsOn()` (`None`: not a vehicle).
    fn vehicle_is_on(&mut self, ent: u64) -> Option<bool>;
    /// `Invoke(callback, 0f)`
    fn invoke_now(&mut self, ent: u64, call: Deferred);
    /// `InvokeRandomized(CheckSleepState, delay, repeat, variance)`
    fn invoke_randomized_check_sleep(&mut self, ent: u64, delay: f32, repeat: f32, variance: f32);
    /// `DoCycle(forced: true)` — the point forces (not ported).
    fn do_cycle_forced(&mut self, ent: u64);
    /// `(rigidBody.linearDamping, angularDamping)`; `None`: no body.
    fn body_damping(&mut self, ent: u64) -> Option<(f32, f32)>;
    fn set_body_damping(&mut self, ent: u64, linear: f32, angular: f32);
    /// `SubmergedChanged?.Invoke(submerged)`
    fn submerged_changed(&mut self, ent: u64, submerged: bool);
}

/// port: Buoyancy.get_InWater
pub fn in_water(b: &Buoyancy) -> bool {
    b.submerged_fraction > b.required_submerged_fraction
}

/// port: Buoyancy.get_timeOutOfWater
pub fn time_out_of_water(b: &Buoyancy) -> f32 {
    b.time_out_of_water
}

/// port: Buoyancy.set_timeOutOfWater
pub fn set_time_out_of_water(b: &mut Buoyancy, v: f32) {
    b.time_out_of_water = v;
}

/// port: Buoyancy.get_BuoyancyPriority
pub fn buoyancy_priority(b: &Buoyancy) -> Priority {
    b.priority
}

/// port: Buoyancy.DefaultWaterImpact
pub fn default_water_impact() -> &'static str {
    DEFAULT_WATER_IMPACT
}

/// port: Buoyancy.Awake — `forVehicle` is the env's; `InvokeRandomized(CheckSleepState, 0.5, 5, 1)`.
pub fn awake(env: &mut dyn BuoyancyEnv, b: &Buoyancy) {
    env.invoke_randomized_check_sleep(b.ent, 0.5, 5.0, 1.0);
}

/// port: Buoyancy.Sleep
pub fn sleep(env: &mut dyn BuoyancyEnv, b: &mut Buoyancy) {
    let iw = in_water(b);
    if env.buoyancy_sleep(b.ent, iw) != Some(true) && env.has_body(b.ent) {
        env.body_sleep(b.ent);
    }
    b.enabled = false;
    env.disable_buoyancy(b.ent);
}

/// port: Buoyancy.Wake — `marine::buoyancy_wake`, plus `enabled` here.
pub fn wake(env: &mut dyn BuoyancyEnv, b: &mut Buoyancy) {
    buoyancy_wake(env, b.ent);
    b.enabled = true;
}

/// port: Buoyancy.HasLocalPlayers — a connection within 100 m.
pub fn has_local_players(env: &mut dyn BuoyancyEnv, b: &Buoyancy) -> bool {
    let p = env.position(b.ent);
    env.has_close_connections(p, 100.0)
}

/// port: Buoyancy.ShouldWake(Boolean)
pub fn should_wake_with(has_local_players: bool) -> bool {
    has_local_players
}

/// port: Buoyancy.ShouldWake()
pub fn should_wake(env: &mut dyn BuoyancyEnv, b: &Buoyancy) -> bool {
    should_wake_with(has_local_players(env, b))
}

/// port: Buoyancy.CheckSleepState
pub fn check_sleep_state(env: &mut dyn BuoyancyEnv, b: &mut Buoyancy) {
    let Some((sleeping, kinematic)) = env.body_sleep_state(b.ent) else { return };
    b.has_local_players = has_local_players(env, b);
    let asleep = sleeping || kinematic;
    let mut want_sleep = asleep || (!b.has_local_players && b.time_in_water > 6.0);
    if env.vehicle_is_on(b.ent) == Some(true) {
        want_sleep = false;
    }
    if b.enabled && want_sleep {
        env.invoke_now(b.ent, Deferred::Sleep);
        return;
    }
    if !b.enabled && b.has_local_players && !b.had_local_players {
        env.do_cycle_forced(b.ent);
    }
    let want_wake = !asleep || should_wake_with(b.has_local_players);
    if !b.enabled && want_wake {
        env.invoke_now(b.ent, Deferred::Wake);
    }
    b.had_local_players = b.has_local_players;
}

/// A changed submerged state swaps the body's drag (when `useUnderwaterDrag`) and fires
/// `SubmergedChanged` — `UpdateSubmergedState`'s and `DoCycle`'s shared tail.
fn on_submerged(env: &mut dyn BuoyancyEnv, b: &mut Buoyancy, was: bool) {
    let now = b.submerged_fraction > 0.0;
    if was == now {
        return;
    }
    if b.use_underwater_drag
        && let Some((lin, ang)) = env.body_damping(b.ent)
    {
        if now {
            b.default_drag = lin;
            b.default_angular_drag = ang;
            env.set_body_damping(b.ent, b.underwater_drag, b.underwater_drag);
        } else {
            env.set_body_damping(b.ent, b.default_drag, b.default_angular_drag);
        }
    }
    env.submerged_changed(b.ent, now);
}

/// port: Buoyancy.UpdateSubmergedState — per component, against its state before the batch.
pub fn update_submerged_state(env: &mut dyn BuoyancyEnv, list: &mut [Buoyancy], was_submerged: &[bool]) {
    for (b, &was) in list.iter_mut().zip(was_submerged) {
        on_submerged(env, b, was);
    }
}

/// port: Buoyancy.GetPointDataCount — all points at High priority, else one.
pub fn get_point_data_count(b: &Buoyancy) -> usize {
    if b.priority == Priority::High { b.point_data } else { 1 }
}

/// port: Buoyancy.InitPointArrays
pub fn init_point_arrays(b: &mut Buoyancy) {
    b.point_arrays = b.points;
    b.inited_point_arrays = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_water_and_point_counts() {
        let mut b = Buoyancy { submerged_fraction: 0.6, point_data: 4, points: 3, ..Buoyancy::default() };
        assert!(in_water(&b));
        b.submerged_fraction = 0.5;
        assert!(!in_water(&b));
        assert_eq!(get_point_data_count(&b), 4);
        b.priority = Priority::Low;
        assert_eq!(get_point_data_count(&b), 1);
        init_point_arrays(&mut b);
        assert_eq!((b.point_arrays, b.inited_point_arrays), (3, true));
    }
}
