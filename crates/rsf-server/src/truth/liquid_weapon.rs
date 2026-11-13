//! `LiquidWeapon` prefab fields (entities.json): the water gun and pistol.

use serde_json::Value;

use super::weapon::{curve, damage_list};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiquidWeaponFields {
    pub fire_rate: f32,
    pub max_range: f32,
    pub fire_amount_ml: i32,
    pub max_pressure: i32,
    pub pressure_loss_per_tick: i32,
    pub pressure_gained_per_pump: i32,
    pub min_dmg_radius: f32,
    pub max_dmg_radius: f32,
    pub splash_radius: f32,
    pub requires_pumping: bool,
    pub use_falloff_curve: bool,
    pub falloff_curve: Vec<[f32; 4]>,
    pub pumping_block_duration: f32,
    pub damage: Vec<(usize, f32)>,
}

fn f(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32)
}

fn b(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub fn parse(v: &Value, chain: &[String]) -> Option<LiquidWeaponFields> {
    chain.iter().any(|c| c == "LiquidWeapon").then(|| LiquidWeaponFields {
        fire_rate: f(v, "FireRate", 0.2),
        max_range: f(v, "MaxRange", 10.0),
        fire_amount_ml: f(v, "FireAmountML", 100.0) as i32,
        max_pressure: f(v, "MaxPressure", 100.0) as i32,
        pressure_loss_per_tick: f(v, "PressureLossPerTick", 5.0) as i32,
        pressure_gained_per_pump: f(v, "PressureGainedPerPump", 25.0) as i32,
        min_dmg_radius: f(v, "MinDmgRadius", 0.15),
        max_dmg_radius: f(v, "MaxDmgRadius", 0.15),
        splash_radius: f(v, "SplashRadius", 2.0),
        requires_pumping: b(v, "RequiresPumping"),
        use_falloff_curve: b(v, "UseFalloffCurve"),
        falloff_curve: curve(v, "FalloffCurve"),
        pumping_block_duration: f(v, "PumpingBlockDuration", 0.5),
        damage: damage_list(v, "Damage"),
    })
}
