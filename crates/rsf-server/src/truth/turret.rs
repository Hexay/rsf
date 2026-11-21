//! `GunTrap` prefab fields (entities.json): what `rsf_deploy::turrets::gun_trap` fires.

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
