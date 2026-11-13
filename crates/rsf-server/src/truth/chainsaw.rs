//! `Chainsaw` prefab fields (entities.json).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct ChainsawFields {
    pub max_ammo: i32,
    /// The prefab's `ammo`: a new one's fuel.
    pub ammo: i32,
    pub fuel_per_sec: f32,
    pub reload_duration: f32,
    pub engine_start_chance: f32,
    /// `fuelType`'s shortname.
    pub fuel_type: String,
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32)
}

pub fn parse(v: &Value, chain: &[String]) -> Option<ChainsawFields> {
    chain.iter().any(|c| c == "Chainsaw").then(|| ChainsawFields {
        max_ammo: f(v, "maxAmmo", 100.0) as i32,
        ammo: f(v, "ammo", 100.0) as i32,
        fuel_per_sec: f(v, "fuelPerSec", 1.0),
        reload_duration: f(v, "reloadDuration", 2.5),
        engine_start_chance: f(v, "engineStartChance", 0.33),
        fuel_type: v
            .get("fuelType")
            .and_then(Value::as_str)
            .map_or("lowgradefuel", |s| s.strip_prefix("item:").unwrap_or(s))
            .to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chainsaw_fields() {
        let v: Value = serde_json::from_str(
            r#"{"maxAmmo": 50, "ammo": 0, "fuelPerSec": 0.25, "reloadDuration": 4.5,
                "engineStartChance": 1.0, "fuelType": "item:lowgradefuel"}"#,
        )
        .unwrap();
        let f = parse(&v, &["Chainsaw".into(), "BaseMelee".into()]).unwrap();
        assert_eq!((f.max_ammo, f.ammo, f.fuel_type.as_str()), (50, 0, "lowgradefuel"));
        assert_eq!((f.fuel_per_sec, f.reload_duration, f.engine_start_chance), (0.25, 4.5, 1.0));
        assert!(parse(&v, &["BaseMelee".into()]).is_none());
    }
}
