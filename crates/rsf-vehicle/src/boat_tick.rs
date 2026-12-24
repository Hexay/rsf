//! `BaseBoat`'s fixed update (thrust, flip eject), wake and AI driver tick.

use crate::marine::{MarineEnv, buoyancy_wake};
use crate::math::{V3, add, scale};

pub trait BoatTickEnv: MarineEnv {
    /// `EngineOn()` (virtual: BaseBoat's is a driver and not flipped).
    fn boat_engine_on(&mut self, ent: u64) -> bool;
    /// `buoyancy != null`
    fn has_buoyancy(&mut self, ent: u64) -> bool;
    /// `buoyancy.submergedFraction`
    fn submerged_fraction(&mut self, ent: u64) -> f32;
    /// `thrustPoint.position`
    fn thrust_point(&mut self, ent: u64) -> V3;
    /// `WaterLevel.Test(pos, waves: true, volumes: true, ent)`
    fn water_test_at(&mut self, ent: u64, pos: V3) -> bool;
    /// `transform.right`
    fn right(&mut self, ent: u64) -> V3;
    /// `rigidBody.AddForceAtPosition(force, pos, ForceMode.Force)`
    fn add_force_at_position(&mut self, ent: u64, force: V3, pos: V3);
    /// `ApplyCorrectionForces()` (virtual).
    fn apply_correction_forces(&mut self, ent: u64);
    /// `AnyMounted()`
    fn boat_any_mounted(&mut self, ent: u64) -> bool;
    /// `IsFlipped()`
    fn boat_is_flipped(&mut self, ent: u64) -> bool;
    /// `DismountAllPlayers()`
    fn boat_dismount_all_players(&mut self, ent: u64);
    /// `RemoveAIDriver()`
    fn boat_remove_ai_driver(&mut self, ent: u64);
    /// `aiInputProvider.OnTick(this, TimeSinceLastAIUpdate, ref steering, ref gasPedal)` (`None`: no provider).
    fn ai_provider_tick(&mut self, ent: u64, since_last_update: f32, steering: &mut f32, gas_pedal: &mut f32) -> Option<()>;
}

/// `BaseBoat`'s drive state and prefab fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BoatDrive {
    pub gas_pedal: f32,
    pub steering: f32,
    pub steering_scale: f32,
    pub engine_thrust: f32,
}

impl BoatDrive {
    /// The thrust along `transform.forward`, turned by the steering's share of `transform.right`.
    pub fn thrust(&self, forward: V3, right: V3) -> V3 {
        let s = (self.steering as f64 * self.steering_scale as f64) as f32;
        let dir = crate::math::normalized(add(forward, scale(right, s)));
        scale(dir, (self.gas_pedal as f64 * self.engine_thrust as f64) as f32)
    }
}

/// port: BaseBoat.OnServerWake()
pub fn boat_on_server_wake(env: &mut dyn BoatTickEnv, ent: u64) {
    if env.has_buoyancy(ent) {
        buoyancy_wake(env, ent);
    }
}

/// port: BaseBoat.RunAIDriverTick() — `since` is `TimeSinceLastAIUpdate`.
pub fn boat_run_ai_driver_tick(env: &mut dyn BoatTickEnv, ent: u64, d: &mut BoatDrive, since: f32) {
    if env.ai_provider_tick(ent, since, &mut d.steering, &mut d.gas_pedal).is_none() {
        env.boat_remove_ai_driver(ent);
    }
}

/// port: BaseBoat.VehicleFixedUpdate() — `base` is `BaseVehicle.VehicleFixedUpdate`; `skip` is
/// `SkipBoatForcedUpdate`; `debug_eject_ai` only logs.
pub fn boat_fixed_update(env: &mut dyn BoatTickEnv, ent: u64, d: &mut BoatDrive, skip: bool, base: impl FnOnce(&mut dyn BoatTickEnv)) {
    if !env.boat_engine_on(ent) {
        d.gas_pedal = 0.0;
        d.steering = 0.0;
    }
    base(env);
    if skip {
        return;
    }
    if !env.is_dead(ent) {
        env.apply_correction_forces(ent);
    }
    if d.gas_pedal != 0.0 && env.submerged_fraction(ent) > 0.3 {
        let p = env.thrust_point(ent);
        if env.water_test_at(ent, p) {
            let (f, r) = (env.forward(ent), env.right(ent));
            let force = d.thrust(f, r);
            let p = env.thrust_point(ent);
            env.add_force_at_position(ent, force, p);
        }
    }
    if env.boat_any_mounted(ent) && env.boat_is_flipped(ent) {
        env.boat_dismount_all_players(ent);
    }
}
