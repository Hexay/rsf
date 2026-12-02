//! `basefields.json` (tools/truth BaseFieldDump.BaseFields): per entity prefab, the serialized fields
//! `BaseNetworkable` and `BaseEntity` declare (entities.json `fields` stop at BaseEntity), in Ser's
//! value forms. Absent prefab or field: the C# initializer (`enableSaving` true, `syncPosition` false).

use std::collections::HashMap;

use serde_json::Value;

use crate::Error;

pub const PREFAB_BASE_FILE: &str = "basefields.json";

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default)]
pub struct PrefabBaseFields {
    by_id: HashMap<u32, serde_json::Map<String, Value>>,
}

impl PrefabBaseFields {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("basefields: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let mut by_id = HashMap::new();
        for p in v["prefabs"].as_array().ok_or_else(|| bad("no prefabs"))? {
            let (Some(id), Some(f)) = (p["prefabID"].as_u64(), p["fields"].as_object()) else { continue };
            by_id.insert(id as u32, f.clone());
        }
        Ok(PrefabBaseFields { by_id })
    }

    /// The raw serialized value of `field` on prefab `id`.
    pub fn field(&self, id: u32, field: &str) -> Option<&Value> {
        self.by_id.get(&id)?.get(field)
    }

    fn flag(&self, id: u32, field: &str, default: bool) -> bool {
        self.field(id, field).and_then(Value::as_bool).unwrap_or(default)
    }

    /// `BaseEntity.enableSaving`.
    pub fn enable_saving(&self, id: u32) -> bool {
        self.flag(id, "enableSaving", true)
    }

    /// `BaseEntity.syncPosition`.
    pub fn sync_position(&self, id: u32) -> bool {
        self.flag(id, "syncPosition", false)
    }
}
