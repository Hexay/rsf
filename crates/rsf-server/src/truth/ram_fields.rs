//! `BatteringRam` attack fields from entities.json; the damage point's local pose is
//! components.json's `RamNodes.damagePoint` (`truth::components`).

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RamFields {
    /// `damageTypes`: (DamageType index, amount).
    pub damage_types: Vec<(usize, f32)>,
    pub head_damage_per_hit: f32,
    /// `impactEffects`: (materialName, prefab path).
    pub impact_effects: Vec<(String, String)>,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<RamFields> {
    if !chain.iter().any(|c| c == "BatteringRam") {
        return None;
    }
    let impacts = v.get("impactEffects").and_then(Value::as_array).into_iter().flatten();
    Some(RamFields {
        damage_types: super::weapon::damage_list(v, "damageTypes"),
        head_damage_per_hit: v.get("headDamagePerHit").and_then(Value::as_f64).unwrap_or(20.0) as f32,
        impact_effects: impacts
            .filter_map(|i| Some((i.get("materialName")?.as_str()?.to_owned(), i.get("prefab")?.as_str().unwrap_or_default().to_owned())))
            .collect(),
    })
}
