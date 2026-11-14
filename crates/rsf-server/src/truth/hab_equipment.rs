//! `ItemModHABEquipment` (items.json) and `HotAirBalloonArmor` / `HealthThresholdToggle`
//! (entities.json, components.json `HealthThresholds`): the balloon's equipment
//! (`vehicle::balloon_equip`).

use serde_json::Value;

/// An item's `ItemModHABEquipment`.
#[derive(Debug, Clone, PartialEq)]
pub struct HabEquipment {
    pub prefab: u32,
    pub max_equip_count: i32,
    pub ground_equip_only: bool,
    pub delay_next_upgrade_on_remove: f32,
    pub apply_effect: Option<String>,
}

pub fn parse_item(components: &[serde_json::Map<String, Value>], prefabs: &super::Prefabs) -> Option<HabEquipment> {
    let c = components.iter().find(|c| c.get("$type").and_then(Value::as_str) == Some("ItemModHABEquipment"))?;
    Some(HabEquipment {
        prefab: prefabs.id_of(c.get("Prefab")?.as_str()?)?,
        max_equip_count: c.get("MaxEquipCount").and_then(Value::as_i64).unwrap_or(1) as i32,
        ground_equip_only: c.get("GroundEquipOnly").and_then(Value::as_bool).unwrap_or(true),
        delay_next_upgrade_on_remove: c.get("DelayNextUpgradeOnRemoveDuration").and_then(Value::as_f64).unwrap_or(60.0) as f32,
        apply_effect: c.get("applyEffect").and_then(Value::as_str).map(str::to_owned),
    })
}

/// `HealthThresholdToggle.ThresholdEntry`: `side` 0..4 = Front, Back, Left, Right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Threshold {
    pub disable_at: f32,
    pub side: usize,
}

pub fn parse_thresholds(c: &Value) -> Option<Vec<Threshold>> {
    let side = |s: &str| ["Front", "Back", "Left", "Right"].iter().position(|n| *n == s);
    c.get("entries")?
        .as_array()?
        .iter()
        .map(|e| Some(Threshold { disable_at: e.get("disableAtHealthFraction")?.as_f64()? as f32, side: side(e.get("side")?.as_str()?)? }))
        .collect()
}
