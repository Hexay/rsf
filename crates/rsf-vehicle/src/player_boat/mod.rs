//! `PlayerBoat`'s engine-free parts (docs/server/VEHICLES.md § Player boats): the aboard check and
//! power-down, thrust and `EngineOn`, the drag and max-velocity caches' update functions, decay.
//! `CalcSailsForces` is in [`sails`], `CalcEnginesForces` in [`engines`], `RudderTorque` in [`rudder`]. Buoyancy and
//! beaching are the body's; triggers, water depth and shore distance are [`BoatEnv`] leaves.

pub mod drag;
pub mod engines;
pub mod parts;
pub mod rudder;
pub mod sails;

use crate::env::{Env, traced};
use crate::math::{inverse_lerp, lerp};
use drag::V3;
use parts::{Sail, SmallEngine};
use rsf_vectors::format::f32_val;
use serde_json::Value;

/// The engine's answers a player boat needs beyond [`Env`].
pub trait BoatEnv: Env {
    /// `Time.realtimeSinceStartup`
    fn realtime(&self) -> f32;
    /// `AnyPlayersOnBoat`: a driver, a player in a block's `TriggerParent`, or on a ramp, plank
    /// or ladder child.
    fn any_players_on_boat(&mut self, ent: u64) -> bool;
    /// `BaseVehicle.IsFlipped`
    fn is_flipped(&mut self, ent: u64) -> bool;
    /// `WaterLevel.GetOverallWaterDepth(pos, waves: false, volumes: false)`
    fn overall_water_depth(&mut self, pos: V3) -> f32;
    /// `TerrainTexturing.GetCoarseDistanceToShore` (the indirect job's per-point answer).
    fn coarse_shore_distance(&mut self, pos: V3) -> f32;
    /// `BaseBoat.WaterVehicleDecay(this, 60, timeSinceLastUsed, minutes, minutes, delay, preventDecayIndoors)`.
    fn water_vehicle_decay(&mut self, ent: u64, since_used: f32, minutes: f32, start_delay_minutes: f32);
}

/// The convars it reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Convars {
    pub powerdown_on_no_players: bool,
    pub velocity_max: f32,
    pub decay_minutes: f32,
    pub decay_start_delay_minutes: f32,
}

impl Default for Convars {
    fn default() -> Self {
        Self { powerdown_on_no_players: true, velocity_max: 15.0, decay_minutes: 720.0, decay_start_delay_minutes: 1440.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayerBoat {
    pub id: u64,
    pub flags: i32,
    pub health_fraction: f32,
    pub steering: f32,
    pub anchored: bool,
    pub cached_players_aboard: bool,
    /// `approxTimestampNoPlayersAboard` (−∞ until the first change).
    pub no_players_since: f32,
    pub power_down_grace_expire: f32,
    /// `timeSinceLastUsed`'s stored `Time.time`.
    pub last_used: f32,
    /// `dragByAngle`'s baked table and its angle step (`BakeDragAngles` is physics).
    pub drag_table: Option<(Vec<f32>, i32)>,
    pub forward: V3,
    pub up: V3,
    pub velocity: V3,
    pub plane_fit: Vec<V3>,
    pub sails: Vec<Sail>,
    pub engines: Vec<SmallEngine>,
    /// Steering wheels: net id, `ServerSteeringRotation`.
    pub wheels: Vec<(u64, f32)>,
    pub cv: Convars,
}

impl PlayerBoat {
    fn dying(&self) -> bool {
        self.flags & parts::flag::BROKEN != 0
    }

    /// `TotalThrust` = `SailThrust` + `EngineThrust`, each a float sum.
    pub fn total_thrust(&self, now: f32) -> f32 {
        let sails = self.sails.iter().map(|s| f64::from(s.current_thrust(now))).sum::<f64>() as f32;
        let engines = self.engines.iter().map(|e| f64::from(e.current_thrust())).sum::<f64>() as f32;
        (f64::from(sails) + f64::from(engines)) as f32
    }

    fn rudder_in_deadzone(&self) -> bool {
        self.steering.abs() < 0.02
    }
}

/// port: PlayerBoat.CheckForPlayersAboard
pub fn check_for_players_aboard(env: &mut dyn BoatEnv, b: &mut PlayerBoat) {
    traced(env, "PlayerBoat.CheckForPlayersAboard", Some(b.id), &[], |env| {
        if env.time() < b.power_down_grace_expire {
            return;
        }
        let was = b.cached_players_aboard;
        let id = b.id;
        b.cached_players_aboard = traced(env, "PlayerBoat.AnyPlayersOnBoat", Some(id), &[], |env| env.any_players_on_boat(id));
        if was != b.cached_players_aboard {
            b.no_players_since = if b.cached_players_aboard { 0.0 } else { env.realtime() };
        }
        if !b.cached_players_aboard && b.cv.powerdown_on_no_players && needs_power_down(b) {
            power_down(env, b, false);
        }
    })
}

/// port: PlayerBoat.NeedsPowerDown
pub fn needs_power_down(b: &PlayerBoat) -> bool {
    b.sails.iter().any(|s| !s.raising() && (s.lowered() || s.lowering())) || b.engines.iter().any(SmallEngine::is_on) || b.steering != 0.0
}

/// port: PlayerBoat.PowerDown — sails raised, engines off, `desiredDrag.ForceNextRun` (its cache
/// is the body's), each wheel's `ResetSteering`.
pub fn power_down(env: &mut dyn BoatEnv, b: &mut PlayerBoat, force: bool) {
    traced(env, "PlayerBoat.PowerDown", Some(b.id), &[("force", Value::Bool(force))], |env| {
        if !(b.cv.powerdown_on_no_players || force) {
            return;
        }
        let interactable = !b.dying();
        for s in &mut b.sails {
            parts::sail_raise(env, s, interactable);
        }
        for e in &mut b.engines {
            parts::engine_turn_off(env, e);
        }
        for w in &mut b.wheels {
            w.1 = 0.0;
            b.steering = 0.0;
        }
    })
}

/// port: PlayerBoat.CurrentThrust
pub fn current_thrust(env: &mut dyn BoatEnv, b: &PlayerBoat) -> f32 {
    traced(env, "PlayerBoat.CurrentThrust", Some(b.id), &[], |env| if b.anchored { 0.0 } else { b.total_thrust(env.time()) })
}

/// port: PlayerBoat.EngineOn — thrust, or the rudder out of its deadzone.
pub fn engine_on(env: &mut dyn BoatEnv, b: &PlayerBoat) -> bool {
    traced(env, "PlayerBoat.EngineOn", Some(b.id), &[], |env| current_thrust(env, b) > 0.0 || !b.rudder_in_deadzone())
}

/// port: PlayerBoat.EngineOnEligible
pub fn engine_on_eligible(env: &mut dyn BoatEnv, b: &PlayerBoat) -> bool {
    traced(env, "PlayerBoat.EngineOnEligible", Some(b.id), &[], |env| engine_on(env, b) && !env.is_flipped(b.id) && b.health_fraction > 0.0)
}

/// port: PlayerBoat.CalculateDesiredDrag — `desiredDrag`'s update (refresh 1 s ± 0.5).
pub fn calculate_desired_drag(env: &mut dyn BoatEnv, b: &PlayerBoat) -> f32 {
    traced(env, "PlayerBoat.CalculateDesiredDrag", Some(b.id), &[], |env| {
        if b.total_thrust(env.time()).abs() <= f32::from_bits(1) {
            return 1.5;
        }
        drag::get_drag(b.drag_table.as_ref(), b.forward, b.up, b.velocity)
    })
}

/// port: PlayerBoat.CalculateAdjustedMaxVelocity — `adjustedVelocityMax`'s update: slower in
/// shallow water and near the shore, over the three plane-fit points.
pub fn calculate_adjusted_max_velocity(env: &mut dyn BoatEnv, b: &PlayerBoat) -> f32 {
    traced(env, "PlayerBoat.CalculateAdjustedMaxVelocity", Some(b.id), &[], |env| {
        let mut depths = Vec::new();
        for &p in &b.plane_fit {
            let pos = Value::from(p.iter().map(|&x| f32_val(x)).collect::<Vec<_>>());
            depths.push(traced(env, "WaterLevel.GetOverallWaterDepth", None, &[("pos", pos)], |env| env.overall_water_depth(p)));
        }
        let shores: Vec<f32> = b.plane_fit.iter().map(|&p| env.coarse_shore_distance(p)).collect();
        max_velocity(b.cv.velocity_max, &depths, &shores)
    })
}

/// `CalculateAdjustedMaxVelocity` of what it read at the plane-fit points.
pub fn max_velocity(velocity_max: f32, depths: &[f32], shores: &[f32]) -> f32 {
    let least = |all: &[f32]| all.iter().copied().fold(f32::MAX, f32::min);
    let a = lerp(0.3, 1.0, inverse_lerp(20.0, 50.0, least(shores)));
    let b = lerp(0.3, 1.0, inverse_lerp(3.0, 7.0, least(depths)));
    (f64::from(velocity_max) * f64::from(a.min(b))) as f32
}

/// port: PlayerBoat.BoatDecay (`InvokeRandomized(Random.Range(30, 60), 60, 6)` from ServerInit).
pub fn boat_decay(env: &mut dyn BoatEnv, b: &PlayerBoat) {
    traced(env, "PlayerBoat.BoatDecay", Some(b.id), &[], |env| {
        let since = (f64::from(env.time()) - f64::from(b.last_used)) as f32;
        let (m, delay) = (b.cv.decay_minutes, b.cv.decay_start_delay_minutes);
        let args = [
            ("decayTickRate", f32_val(60.0)),
            ("timeSinceLastUsed", f32_val(since)),
            ("outsideDecayMinutes", f32_val(m)),
            ("deepWaterDecayMinutes", f32_val(m)),
            ("decayStartDelayMinutes", f32_val(delay)),
        ];
        traced(env, "BaseBoat.WaterVehicleDecay", None, &args, |env| env.water_vehicle_decay(b.id, since, m, delay));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_down_needed() {
        let mut b = PlayerBoat::default();
        assert!(!needs_power_down(&b));
        b.steering = 0.01;
        assert!(needs_power_down(&b));
        b.steering = 0.0;
        b.sails.push(Sail { flags: parts::flag::RESERVED3 | parts::flag::RAISING, ..Default::default() });
        assert!(!needs_power_down(&b));
        b.sails[0].flags = parts::flag::LOWERING;
        assert!(needs_power_down(&b));
    }
}
