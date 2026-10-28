//! `FireBall` prefab fields (entities.json).

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireBallFields {
    pub life_time: (f32, f32),
    pub tick_rate: f32,
    pub damage_per_second: f32,
    pub radius: f32,
    pub water_to_extinguish: i32,
    pub attack_layers: i32,
    pub ignore_npc: bool,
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
        attack_layers: f(v, "AttackLayers", 1_220_225_809.0) as i32,
        ignore_npc: v.get("ignoreNPC").and_then(Value::as_bool).unwrap_or(false),
    })
}
