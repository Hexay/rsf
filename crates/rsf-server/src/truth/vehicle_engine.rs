//! Engine and fuel prefab fields (`vehicle::engine`, crate rsf-vehicle): `GroundVehicle`'s and
//! `PlayerHelicopter`'s controller arguments, the fuel rates, `VehicleModuleEngine.engine`.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EngineFields {
    /// `engineStartupTime`
    pub startup_time: f32,
    /// `waterloggedPoint != null`
    pub waterlogged_point: bool,
    /// `idleFuelPerSec` / `maxFuelPerSec` (vehicle) or `engine.*` (engine module); a helicopter's
    /// `fuelPerSec` is the max.
    pub idle_fuel_per_sec: f32,
    pub max_fuel_per_sec: f32,
    /// `engine.engineKW` (engine module).
    pub kw: i32,
    /// `Bike.hasBell`
    pub has_bell: bool,
    /// `Bike.hasBunnyhop`
    pub has_bunnyhop: bool,
    /// `Bike.poweredBy == Fuel`.
    pub fuel_powered: bool,
    /// `poweredBy == Human`: `percentFood` (`HumanFuelSystem`), `sprintTime`, `sprintRegenTime`.
    pub human: Option<(f32, f32, f32)>,
    /// `Bike.playerDamageThreshold` / `playerDeathThreshold` (a bike; `None` otherwise).
    pub bike_player_damage: Option<(f32, f32)>,
    /// `BaseSubmarine.timeUntilAutoSurface`
    pub auto_surface: f32,
    /// `BaseSubmarine.reloadTime` (torpedoes).
    pub reload_time: f32,
    /// `TrainEngine.engineForce` / `maxSpeed` / `engineSlowedMaxVel`.
    pub engine_force: f32,
    pub max_speed: f32,
    pub slowed_max_vel: f32,
    /// `TrainEngine.engineDamageToSlow` / `engineDamageTimeframe` / `engineSlowedTime`.
    pub damage_to_slow: f32,
    pub damage_timeframe: f32,
    pub slowed_time: f32,
    /// `TrainEngine.mustMountFromPlatform` / `lootablesAreOnPlatform`.
    pub mount_from_platform: bool,
    pub loot_from_platform: bool,
    /// `Snowmobile.badTerrainDrag`
    pub bad_terrain_drag: f32,
    /// `BaseHelicopter.liftDotMax`
    pub lift_dot_max: f32,
    pub heli: Option<rsf_vehicle::heli_move::HeliTune>,
}

fn heli_tune(v: &Value) -> rsf_vehicle::heli_move::HeliTune {
    let axis = |k: &str| v.get("torqueScale").map_or(0.0, |t| f(t, k, 0.0));
    rsf_vehicle::heli_move::HeliTune {
        engine_thrust_max: f(v, "engineThrustMax", 0.0),
        torque_scale: [axis("x"), axis("y"), axis("z")],
        alt_force_dot_min: f(v, "altForceDotMin", 0.85),
        lift_fraction: f(v, "liftFraction", 0.25),
        thrust_lerp_speed: f(v, "thrustLerpSpeed", 1.0),
        motor_force: f(v, "motorForceConstant", 0.0),
        brake_force: f(v, "brakeForceConstant", 0.0),
    }
}

fn f(v: &Value, k: &str, d: f32) -> f32 {
    v.get(k).and_then(Value::as_f64).map_or(d, |x| x as f32)
}

/// `None` unless the prefab is a `GroundVehicle`, `PlayerHelicopter`, `MotorRowboat`,
/// `HotAirBalloon`, `BaseSubmarine`, `TrainEngine` or a `VehicleModuleEngine`.
pub fn parse(v: &Value, chain: &[String]) -> Option<EngineFields> {
    let is = |t: &str| chain.iter().any(|c| c == t);
    if is("VehicleModuleEngine") {
        let e = v.get("engine")?;
        return Some(EngineFields {
            kw: e.get("engineKW").and_then(Value::as_i64).unwrap_or(0) as i32,
            idle_fuel_per_sec: f(e, "idleFuelPerSec", 0.25),
            max_fuel_per_sec: f(e, "maxFuelPerSec", 0.25),
            ..Default::default()
        });
    }
    if is("PlayerHelicopter") {
        // the controller's arguments are constants in InitShared: 5 s, `waterSample`
        return Some(EngineFields {
            startup_time: 5.0,
            waterlogged_point: v.get("waterSample").is_some_and(|p| !p.is_null()),
            max_fuel_per_sec: f(v, "fuelPerSec", 0.25),
            fuel_powered: true,
            lift_dot_max: f(v, "liftDotMax", 0.75),
            heli: Some(heli_tune(v)),
            ..Default::default()
        });
    }
    if is("MotorRowboat") || is("HotAirBalloon") {
        // no controller: the fuel system and `fuelPerSec` only
        return Some(EngineFields { max_fuel_per_sec: f(v, "fuelPerSec", 0.1), fuel_powered: true, ..Default::default() });
    }
    if is("BaseSubmarine") {
        return Some(EngineFields {
            startup_time: f(v, "engineStartupTime", 0.5),
            idle_fuel_per_sec: f(v, "idleFuelPerSec", 0.03),
            max_fuel_per_sec: f(v, "maxFuelPerSec", 0.15),
            fuel_powered: true,
            auto_surface: f(v, "timeUntilAutoSurface", 300.0),
            reload_time: f(v, "reloadTime", 1.5),
            ..Default::default()
        });
    }
    if is("DiverPropulsionVehicle") {
        return Some(EngineFields {
            startup_time: f(v, "engineStartupTime", 0.5),
            idle_fuel_per_sec: f(v, "idleFuelPerSec", 0.03),
            max_fuel_per_sec: f(v, "maxFuelPerSec", 0.15),
            fuel_powered: true,
            auto_surface: f(v, "timeUntilAutoSurface", 300.0),
            ..Default::default()
        });
    }
    if is("TrainEngine") {
        return Some(EngineFields {
            startup_time: f(v, "engineStartupTime", 1.0),
            idle_fuel_per_sec: f(v, "idleFuelPerSec", 0.05),
            max_fuel_per_sec: f(v, "maxFuelPerSec", 0.15),
            fuel_powered: true,
            engine_force: f(v, "engineForce", 50000.0),
            max_speed: f(v, "maxSpeed", 12.0),
            slowed_max_vel: f(v, "engineSlowedMaxVel", 4.0),
            damage_to_slow: f(v, "engineDamageToSlow", 150.0),
            damage_timeframe: f(v, "engineDamageTimeframe", 10.0),
            slowed_time: f(v, "engineSlowedTime", 10.0),
            mount_from_platform: v.get("mustMountFromPlatform").and_then(Value::as_bool).unwrap_or(true),
            loot_from_platform: v.get("lootablesAreOnPlatform").and_then(Value::as_bool).unwrap_or(true),
            ..Default::default()
        });
    }
    if !is("GroundVehicle") {
        return None;
    }
    if is("BatteringRam") {
        let e = v.get("engine")?;
        return Some(EngineFields {
            startup_time: f(v, "engineStartupTime", 0.5),
            waterlogged_point: v.get("waterloggedPoint").is_some_and(|p| !p.is_null()),
            idle_fuel_per_sec: f(e, "idleFuelPerSec", 0.25),
            max_fuel_per_sec: f(e, "maxFuelPerSec", 0.25),
            fuel_powered: true,
            ..Default::default()
        });
    }
    Some(EngineFields {
        startup_time: f(v, "engineStartupTime", 0.5),
        waterlogged_point: v.get("waterloggedPoint").is_some_and(|p| !p.is_null()),
        idle_fuel_per_sec: f(v, "idleFuelPerSec", 0.03),
        max_fuel_per_sec: f(v, "maxFuelPerSec", 0.15),
        kw: 0,
        has_bell: v.get("hasBell").and_then(Value::as_bool).unwrap_or(false),
        has_bunnyhop: v.get("hasBunnyhop").and_then(Value::as_bool).unwrap_or(false),
        fuel_powered: v.get("poweredBy").and_then(Value::as_str).is_none_or(|p| p == "Fuel"),
        human: (v.get("poweredBy").and_then(Value::as_str) == Some("Human"))
            .then(|| (f(v, "percentFood", 0.5).clamp(0.0, 1.0), f(v, "sprintTime", 5.0), f(v, "sprintRegenTime", 10.0))),
        bike_player_damage: is("Bike").then(|| (f(v, "playerDamageThreshold", 40.0), f(v, "playerDeathThreshold", 75.0))),
        bad_terrain_drag: f(v, "badTerrainDrag", 1.0),
        ..Default::default()
    })
}
