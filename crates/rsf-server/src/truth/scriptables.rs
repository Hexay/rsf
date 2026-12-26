//! `scriptables.json` (tools/truth ScriptableDump): the ScriptableObjects entity prefab fields
//! reference, keyed by the reference entities.json writes (`Type:name`), fields expanded.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::Error;

pub const FILE: &str = "scriptables.json";

#[derive(Debug, Clone, Default)]
pub struct Scriptables {
    objects: HashMap<String, Map<String, Value>>,
    pub gestures: super::gestures::GestureCollection,
}

impl Scriptables {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let v: Map<String, Value> = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        let objects: HashMap<_, _> = v.into_iter().filter_map(|(k, v)| Some((k, v.as_object()?.clone()))).collect();
        let gestures = super::gestures::GestureCollection::parse(|r| objects.get(r)).map_err(|e| format!("{FILE}: {e}"))?;
        Ok(Self { objects, gestures })
    }

    /// The object an entity field's reference (`DeliveryDroneConfig:CobaltDeliveryDroneConfig`) names.
    pub fn get(&self, reference: &str) -> Option<&Map<String, Value>> {
        self.objects.get(reference)
    }
}
