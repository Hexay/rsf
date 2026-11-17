//! `FireBall` prefab fields (entities.json).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct FireBallFields {
    pub life_time: (f32, f32),
    pub tick_rate: f32,
    pub damage_per_second: f32,
    pub radius: f32,
    pub water_to_extinguish: i32,
    pub attack_layers: i32,
    pub ignore_npc: bool,
    pub can_merge: bool,
    /// `spreadSubEntity`'s resource path (`TryToSpread`'s child).
    pub spread_sub_entity: Option<String>,
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32)
}

pub fn parse(v: &Value, chain: &[String]) -> Option<FireBallFields> {
    chain.iter().any(|c| c == "FireBall").then(|| FireBallFields {
        life_time: (f(v, "lifeTimeMin", 20.0), f(v, "lifeTimeMax", 40.0)),
        tick_rate: f(v, "tickRate", 0.5),
        damage_per_second: f(v, "damagePerSecond", 2.0),
        radius: f(v, "radius", 0.5),
        water_to_extinguish: f(v, "waterToExtinguish", 200.0) as i32,
        attack_layers: v.get("AttackLayers").and_then(Value::as_i64).map_or(1_220_225_809, |m| m as i32),
        ignore_npc: v.get("ignoreNPC").and_then(Value::as_bool).unwrap_or(false),
        can_merge: v.get("canMerge").and_then(Value::as_bool).unwrap_or(false),
        spread_sub_entity: v.get("spreadSubEntity").and_then(Value::as_str).map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fireball_small_heats_three_quarters_a_tick() {
        let v: Value = serde_json::from_str(
            r#"{"AttackLayers": 1084427009, "canMerge": false, "damagePerSecond": 2.5, "ignoreNPC": false,
                "lifeTimeMax": 30.0, "lifeTimeMin": 20.0, "radius": 0.5, "spreadSubEntity": null,
                "tickRate": 0.3, "waterToExtinguish": 10}"#,
        )
        .unwrap();
        let f = parse(&v, &["FireBall".into(), "BaseEntity".into()]).unwrap();
        assert_eq!((f.life_time, f.radius, f.water_to_extinguish, f.attack_layers), ((20.0, 30.0), 0.5, 10, 1_084_427_009));
        assert!((f.damage_per_second * f.tick_rate - 0.75).abs() < 1e-6);
        assert!(parse(&v, &["BaseEntity".into()]).is_none());
    }
}
