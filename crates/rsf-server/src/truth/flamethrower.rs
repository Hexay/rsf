//! `FlameThrower` prefab fields (entities.json).

use serde_json::Value;

use super::weapon::damage_list;

#[derive(Debug, Clone, PartialEq)]
pub struct FlameThrowerFields {
    pub max_ammo: i32,
    /// The prefab's `ammo`: a new one's fuel.
    pub ammo: i32,
    pub fuel_per_sec: f32,
    pub flame_range: f32,
    pub flame_radius: f32,
    pub damage_per_sec: Vec<(usize, f32)>,
    pub player_damage_multiplier: f32,
    pub reload_duration: f32,
    pub fireball_prefab: Option<String>,
    /// `fuelType`'s shortname.
    pub fuel_type: String,
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32)
}

pub fn parse(v: &Value, chain: &[String]) -> Option<FlameThrowerFields> {
    chain.iter().any(|c| c == "FlameThrower").then(|| FlameThrowerFields {
        max_ammo: f(v, "maxAmmo", 100.0) as i32,
        ammo: f(v, "ammo", 100.0) as i32,
        fuel_per_sec: f(v, "fuelPerSec", 0.0),
        flame_range: f(v, "flameRange", 10.0),
        flame_radius: f(v, "flameRadius", 2.5),
        damage_per_sec: damage_list(v, "damagePerSec"),
        player_damage_multiplier: f(v, "playerDamageMultiplier", 4.0),
        reload_duration: f(v, "reloadDuration", 3.5),
        fireball_prefab: v.get("fireballPrefab").and_then(Value::as_str).map(str::to_owned),
        fuel_type: v
            .get("fuelType")
            .and_then(Value::as_str)
            .map_or("lowgradefuel", |s| s.strip_prefix("item:").unwrap_or(s))
            .to_owned(),
    })
}
