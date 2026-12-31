//! What trains hit and what a hit does to them: `traincars.json` (tools/truth TrainCarDump) and the
//! `TrainCar` collision fields of entities.json.

use std::collections::HashMap;

use serde_json::Value;

use super::trains::bits;

/// `HittableByTrains`' prefab fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Hittable {
    pub damage_per_mps: f32,
    pub barricade_multiplier: f32,
    pub min_vel_to_destroy: f32,
    pub vel_reduction: f32,
}

/// `TrainCar.collisionDamageDivide`, `derailCollisionForce`, `collisionEffect`.
#[derive(Debug, Clone, PartialEq)]
pub struct CarHit {
    pub damage_divide: f32,
    pub derail_force: f32,
    pub effect: String,
}

pub fn car(v: &Value) -> Option<CarHit> {
    let f = |k: &str| v.get(k).and_then(Value::as_f64).map(|x| x as f32);
    Some(CarHit {
        damage_divide: f("collisionDamageDivide")?,
        derail_force: f("derailCollisionForce")?,
        effect: v.get("collisionEffect").and_then(Value::as_str).unwrap_or_default().to_owned(),
    })
}

/// By prefab id.
pub fn hittables(j: &Value) -> HashMap<u32, Hittable> {
    let list = j.get("hittable").and_then(Value::as_array).into_iter().flatten();
    list.filter_map(|h| {
        let f = |k: &str| h.get(k).map(bits);
        Some((
            u32::try_from(h.get("prefabID")?.as_u64()?).ok()?,
            Hittable {
                damage_per_mps: f("trainDamagePerMPS")?,
                barricade_multiplier: f("barricadeDamageMultiplier")?,
                min_vel_to_destroy: f("minVelToDestroy")?,
                vel_reduction: f("velReduction")?,
            },
        ))
    })
    .collect()
}

/// `HittableByTrains` of [`json`]; without the file barricades are walls.
pub fn load(truth: &std::path::Path) -> HashMap<u32, Hittable> {
    hittables(&json(truth))
}

/// `<truth>/traincars.json` (`RSF_TRAINCARS_JSON` overrides: a staged dump), null without it.
pub fn json(truth: &std::path::Path) -> Value {
    let path = std::env::var_os("RSF_TRAINCARS_JSON").map_or_else(|| truth.join("traincars.json"), Into::into);
    let Ok(text) = std::fs::read_to_string(&path) else {
        tracing::debug!("train hits: no {}", path.display());
        return Value::Null;
    };
    serde_json::from_str(&text).unwrap_or_else(|e| {
        tracing::warn!("{}: {e}", path.display());
        Value::Null
    })
}
