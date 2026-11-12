//! `Landmine` prefab fields (entities.json): the explosion `Landmine.Explode` runs.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LandmineFields {
    pub min_explosion_radius: f32,
    pub explosion_radius: f32,
    /// `damageTypes`: (DamageType index, amount).
    pub damage_types: Vec<(usize, f32)>,
    pub vibration_level: i32,
    pub explosion_effect: Option<String>,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<LandmineFields> {
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d) as f32;
    chain.iter().any(|c| c == "Landmine").then(|| LandmineFields {
        min_explosion_radius: f("minExplosionRadius", 0.0),
        explosion_radius: f("explosionRadius", 0.0),
        damage_types: super::weapon::damage_list(v, "damageTypes"),
        vibration_level: f("vibrationLevel", 1.0) as i32,
        explosion_effect: v.get("explosionEffect").and_then(Value::as_str).map(str::to_owned),
    })
}
