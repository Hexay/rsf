//! `Shield` prefab fields (entities.json).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct ShieldFields {
    pub on_back_toggle_cooldown: f32,
    /// `Protection`'s asset name.
    pub protection: Option<String>,
    pub damage_mitigation_factor: f32,
    pub max_block_time: f32,
    pub min_block_time: f32,
    pub damage_to_lose_one_second: f32,
    pub charge_delay: f32,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<ShieldFields> {
    let f = |key: &str, default: f32| v.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32);
    chain.iter().any(|c| c == "Shield").then(|| ShieldFields {
        on_back_toggle_cooldown: f("ShieldOnBackToggleCooldown", 3.0),
        protection: v.get("Protection").and_then(Value::as_str).map(|p| super::fields::ref_name(p).to_owned()),
        damage_mitigation_factor: f("DamageMitigationFactor", 0.0),
        max_block_time: f("MaxBlockTime", 4.0),
        min_block_time: f("MinBlockTime", 1.0),
        damage_to_lose_one_second: f("damageToLoseOneSecond", 50.0),
        charge_delay: f("chargeDelay", 1.0),
    })
}
