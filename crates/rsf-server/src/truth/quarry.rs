//! `MiningQuarry` + `BaseResourceExtractor` prefab fields (entities.json).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct QuarryFields {
    pub process_rate: f32,
    pub work_to_add: f32,
    pub work_per_fuel: f32,
    pub is_static: bool,
    /// `QuarryType`: None 0, Basic 1, Sulfur 2, HQM 3.
    pub static_type: i32,
    pub can_extract_liquid: bool,
    pub can_extract_solid: bool,
    /// `engineSwitchPrefab` / `hopperPrefab` / `fuelStoragePrefab.prefabToSpawn` (lowercase paths).
    pub engine_switch: String,
    pub hopper: String,
    pub fuel_storage: String,
}

pub fn quarry_type(name: &str) -> i32 {
    ["None", "Basic", "Sulfur", "HQM"].iter().position(|n| *n == name).unwrap_or(0) as i32
}

pub fn parse(v: &Value, chain: &[String]) -> Option<QuarryFields> {
    let f = |k: &str, d: f32| v.get(k).and_then(Value::as_f64).map_or(d, |x| x as f32);
    let b = |k: &str, d: bool| v.get(k).and_then(Value::as_bool).unwrap_or(d);
    let child = |k: &str| {
        let p = v.get(k).and_then(|c| c.get("prefabToSpawn")).and_then(Value::as_str).unwrap_or_default();
        p.to_lowercase()
    };
    chain.iter().any(|c| c == "MiningQuarry").then(|| QuarryFields {
        process_rate: f("processRate", 5.0),
        work_to_add: f("workToAdd", 15.0),
        work_per_fuel: f("workPerFuel", 1000.0),
        is_static: b("isStatic", false),
        static_type: quarry_type(v.get("staticType").and_then(Value::as_str).unwrap_or("None")),
        can_extract_liquid: b("canExtractLiquid", false),
        can_extract_solid: b("canExtractSolid", true),
        engine_switch: child("engineSwitchPrefab"),
        hopper: child("hopperPrefab"),
        fuel_storage: child("fuelStoragePrefab"),
    })
}
