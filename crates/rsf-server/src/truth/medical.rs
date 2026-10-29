//! `MedicalTool` (+ `AttackEntity.repeatDelay`) prefab fields.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MedicalFields {
    pub repeat_delay: f32,
    pub deploy_delay: f32,
    pub can_use_on_other: bool,
    pub can_revive: bool,
}

/// `None` unless the prefab is a `MedicalTool`; absent fields take the C# initialisers.
pub fn parse(v: &Value, chain: &[String]) -> Option<MedicalFields> {
    chain.iter().any(|c| c == "MedicalTool").then(|| MedicalFields {
        repeat_delay: v.get("repeatDelay").and_then(Value::as_f64).unwrap_or(0.5) as f32,
        deploy_delay: v.get("deployDelay").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        can_use_on_other: v.get("canUseOnOther").and_then(Value::as_bool).unwrap_or(true),
        can_revive: v.get("canRevive").and_then(Value::as_bool).unwrap_or(true),
    })
}
