//! `ItemPickup` prefab fields (monument keycards and other placed pickups).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct ItemPickupFields {
    /// Item shortname.
    pub item: String,
    pub amount: i32,
    pub skin: u64,
}

/// `None` unless the prefab is an `ItemPickup` with an item; absent fields take the C#
/// initialisers.
pub fn parse(v: &Value, chain: &[String]) -> Option<ItemPickupFields> {
    if !chain.iter().any(|c| c == "ItemPickup") {
        return None;
    }
    let item = super::fields::ref_name(v.get("itemDef")?.as_str()?).to_owned();
    Some(ItemPickupFields {
        item,
        amount: v.get("amount").and_then(Value::as_i64).unwrap_or(1) as i32,
        skin: v.get("skinOverride").and_then(Value::as_u64).unwrap_or(0),
    })
}
