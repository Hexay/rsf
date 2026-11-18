//! `BaseModularVehicle` and `EngineStorage` prefab fields the modular car spawn reads
//! (`vehicle::modular_car`).

use serde_json::Value;

/// `ModularCar.SpawnSettings`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CarSpawnSettings {
    /// `configurationOptions.Length` (the presets themselves are not dumped: the car's template
    /// children are the one preset's modules).
    pub configurations: i32,
    pub min_start_health: f32,
    pub max_start_health: f32,
    /// `adminBonus`: T1..T3PlusFuel as 1..3, None 0.
    pub admin_tier: i32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModularFields {
    /// `moduleSockets.Length` (a car; 0 otherwise).
    pub sockets: i32,
    /// `spawnSettings` when `useSpawnSettings`.
    pub spawn: Option<CarSpawnSettings>,
    /// `EngineStorage.slotTypes` (an engine storage; empty otherwise).
    pub engine_slots: Vec<String>,
    /// `EngineStorage.internalDamageMultiplier`.
    pub internal_damage: f32,
    /// `EngineStorage.accelerationBoostSlots`, `topSpeedBoostSlots`, `fuelEconomyBoostSlots`.
    pub boost_slots: [i32; 3],
    /// `VehicleModuleSeating.seating.doorsAreLockable`.
    pub doors_lockable: bool,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<ModularFields> {
    let is = |t: &str| chain.iter().any(|c| c == t);
    if !is("BaseModularVehicle") && !is("EngineStorage") && !is("VehicleModuleSeating") {
        return None;
    }
    let spawn = v.get("spawnSettings").filter(|s| s.get("useSpawnSettings").and_then(Value::as_bool) == Some(true)).map(|s| {
        let f = |k: &str| s.get(k).and_then(Value::as_f64).unwrap_or(1.0) as f32;
        CarSpawnSettings {
            configurations: s.get("configurationOptions").and_then(Value::as_array).map_or(0, |a| a.len() as i32),
            min_start_health: f("minStartHealthPercent"),
            max_start_health: f("maxStartHealthPercent"),
            admin_tier: match s.get("adminBonus").and_then(Value::as_str) {
                Some("T1PlusFuel") => 1,
                Some("T2PlusFuel") => 2,
                Some("T3PlusFuel") => 3,
                _ => 0,
            },
        }
    });
    Some(ModularFields {
        sockets: v.get("moduleSockets").and_then(Value::as_array).map_or(0, |a| a.len() as i32),
        spawn,
        engine_slots: v
            .get("slotTypes")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|s| Some(s.as_str()?.to_owned())).collect())
            .unwrap_or_default(),
        internal_damage: v.get("internalDamageMultiplier").and_then(Value::as_f64).unwrap_or(0.5) as f32,
        boost_slots: ["accelerationBoostSlots", "topSpeedBoostSlots", "fuelEconomyBoostSlots"].map(|k| v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32),
        doors_lockable: v.get("seating").and_then(|s| s.get("doorsAreLockable")).and_then(Value::as_bool).unwrap_or(false),
    })
}
