//! `VehicleModuleEngine`: an engine module's performance from its `EngineStorage` parts and
//! health, its drive force and fuel rate.

use crate::env::{Env, traced};
use crate::math::lerp;

/// The `EngineStorage` (parts container) values the module reads.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EngineParts {
    pub is_usable: bool,
    pub acceleration_boost: f32,
    pub top_speed_boost: f32,
    pub fuel_economy_boost: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EngineModule {
    pub id: u64,
    /// `engine.engineKW`, `idleFuelPerSec`, `maxFuelPerSec`
    pub kw: i32,
    pub idle_fuel_per_sec: f32,
    pub max_fuel_per_sec: f32,
    pub health_fraction: f32,
    /// port: VehicleModuleEngine.get_IsUsable
    pub is_usable: bool,
    pub perf_acceleration: f32,
    pub perf_top_speed: f32,
    pub perf_fuel_economy: f32,
    pub perf_overall: f32,
}

/// port: VehicleModuleEngine.GetMaxDriveForce
pub fn get_max_drive_force(env: &mut dyn Env, m: &EngineModule) -> f32 {
    traced(env, "VehicleModuleEngine.GetMaxDriveForce", Some(m.id), &[], |_| max_drive_force(m))
}

/// [`get_max_drive_force`] for a caller without an `Env`; not traced.
pub fn max_drive_force(m: &EngineModule) -> f32 {
    if !m.is_usable { 0.0 } else { (m.kw as f64 * 12.75f32 as f64 * m.perf_top_speed as f64) as f32 }
}

/// port: VehicleModuleEngine.RefreshPerformanceStats — `parts` = `GetContainer() as EngineStorage`.
pub fn refresh_performance_stats(env: &mut dyn Env, m: &mut EngineModule, parts: Option<EngineParts>) {
    traced(env, "VehicleModuleEngine.RefreshPerformanceStats", Some(m.id), &[], |_| {
        match parts {
            None => {
                m.is_usable = false;
                m.perf_acceleration = 0.0;
                m.perf_top_speed = 0.0;
                m.perf_fuel_economy = 0.0;
            }
            Some(p) => {
                m.is_usable = p.is_usable;
                m.perf_acceleration = performance_fraction(m, p.acceleration_boost);
                m.perf_top_speed = performance_fraction(m, p.top_speed_boost);
                m.perf_fuel_economy = performance_fraction(m, p.fuel_economy_boost);
            }
        }
        m.perf_overall = ((m.perf_acceleration as f64 + m.perf_top_speed as f64 + m.perf_fuel_economy as f64) / 3.0) as f32;
    })
}

/// port: VehicleModuleEngine.OnEngineStateChanged
pub fn on_engine_state_changed(env: &mut dyn Env, m: &mut EngineModule, parts: Option<EngineParts>, old: i32, new: i32) {
    let args = [("oldState", serde_json::Value::from(old)), ("newState", serde_json::Value::from(new))];
    traced(env, "VehicleModuleEngine.OnEngineStateChanged", Some(m.id), &args, |env| refresh_performance_stats(env, m, parts))
}

/// port: VehicleModuleEngine.GetPerformanceFraction
fn performance_fraction(m: &EngineModule, boost: f32) -> f32 {
    rsf_vectors::cover::hit("VehicleModuleEngine.GetPerformanceFraction");
    if !m.is_usable {
        return 0.0;
    }
    let health = lerp(0.0, 0.25, m.health_fraction) as f64;
    // Gotcha: the ternary lands in a float local (rounded) before the double sum.
    let parts = if m.health_fraction != 0.0 { (boost as f64 * 0.75f32 as f64) as f32 } else { 0.0 };
    (health + parts as f64) as f32
}

/// port: VehicleModuleEngine.GetAdjustedDriveForce — `max_drive_force` is its `GetMaxDriveForce()`.
pub fn adjusted_drive_force(m: &EngineModule, max_drive_force: f32, abs_speed: f32, top_speed: f32) -> f32 {
    let bias = lerp(0.0002, 0.7, m.perf_acceleration);
    let x = (1.0 - abs_speed as f64 / top_speed as f64) as f32;
    (max_drive_force as f64 * biased_lerp(x, bias) as f64) as f32
}

/// port: MathEx.BiasedLerp
pub fn biased_lerp(x: f32, bias: f32) -> f32 {
    let num = if bias > 0.5 { (1.0 - bias_curve(1.0 - x.abs(), (1.0 - bias as f64) as f32) as f64) as f32 } else { bias_curve(x.abs(), bias) };
    if x < 0.0 { -num } else { num }
}

/// port: MathEx.Bias
fn bias_curve(x: f32, bias: f32) -> f32 {
    if x <= 0.0 || bias <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 || bias >= 1.0 {
        return 1.0;
    }
    if bias == 0.5 {
        return x;
    }
    // MathEx's literal 1.4427f, not LOG2_E
    #[allow(clippy::approx_constant)]
    let p = (rsf_unity::mathf::ln(bias) as f64 * -(1.4427f32 as f64)) as f32;
    rsf_unity::mathf::pow(x, p)
}

/// `VehicleModuleEngine.VehicleFixedUpdate`'s fuel rate at `throttle` (its `GetThrottleInput`).
pub fn fuel_per_second(m: &EngineModule, throttle: f32) -> f32 {
    let rate = lerp(m.idle_fuel_per_sec, m.max_fuel_per_sec, throttle.abs());
    rate / m.perf_fuel_economy
}
