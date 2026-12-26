//! itemloot.json: an `ItemModUnwrap`'s `revealList` tree and the ownership tokens of unwraps and swaps.

use std::collections::HashMap;

use serde_json::Value;

use super::loot::{LootSpawn, spawn};
use crate::Error;

pub const FILE: &str = "itemloot.json";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ItemLoot {
    pub reveal: Option<LootSpawn>,
    /// `ItemModUnwrap.OwnershipPhrase.token`, empty: none.
    pub unwrap_token: String,
    /// `ItemModSwap.OwnershipPhrase.token`, empty: none.
    pub swap_token: String,
}

/// By shortname.
#[derive(Debug, Clone, Default)]
pub struct ItemLoots(HashMap<String, ItemLoot>);

impl ItemLoots {
    pub fn from_json(json: &str) -> Result<Self, Error> {
        let list: Vec<Value> = serde_json::from_str(json).map_err(|e| format!("{FILE}: {e}"))?;
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let row = |v: &Value| {
            let loot = ItemLoot {
                reveal: v.get("revealList").filter(|r| r.is_object()).map(spawn),
                unwrap_token: text(v, "unwrapToken"),
                swap_token: text(v, "swapToken"),
            };
            (text(v, "item"), loot)
        };
        Ok(Self(list.iter().map(row).collect()))
    }

    pub fn get(&self, shortname: &str) -> Option<&ItemLoot> {
        self.0.get(shortname)
    }
}
