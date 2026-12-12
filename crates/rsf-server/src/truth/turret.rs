//! `GunTrap` / `FlameTurret` prefab fields (entities.json): what `rsf_deploy::turrets` fires.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GunTrapFields {
    pub num_pellets: i32,
    pub aim_cone: i32,
    /// `ammoType`'s item shortname.
    pub ammo: String,
    pub gun_fire_effect: String,
}

pub fn parse_gun_trap(v: &Value, chain: &[String]) -> Option<GunTrapFields> {
    let i = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32;
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    chain.iter().any(|c| c == "GunTrap").then(|| GunTrapFields {
        num_pellets: i("numPellets"),
        aim_cone: i("aimCone"),
        ammo: super::fields::ref_name(s("ammoType")).to_owned(),
        gun_fire_effect: s("gun_fire_effect").to_owned(),
    })
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlameTurretFields {
    pub arc: f32,
    pub triggered_duration: f32,
    pub flame_range: f32,
    pub flame_radius: f32,
    pub fuel_per_sec: f32,
    /// `damagePerSec`: (DamageType index, amount).
    pub damage_per_sec: Vec<(usize, f32)>,
    pub triggered_effect: String,
    pub fireball_prefab: String,
}

pub fn parse_flame(v: &Value, chain: &[String]) -> Option<FlameTurretFields> {
    let f = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    chain.iter().any(|c| c == "FlameTurret").then(|| FlameTurretFields {
        arc: f("arc"),
        triggered_duration: f("triggeredDuration"),
        flame_range: f("flameRange"),
        flame_radius: f("flameRadius"),
        fuel_per_sec: f("fuelPerSec"),
        damage_per_sec: super::weapon::damage_list(v, "damagePerSec"),
        triggered_effect: s("triggeredEffect"),
        fireball_prefab: s("fireballPrefab"),
    })
}
