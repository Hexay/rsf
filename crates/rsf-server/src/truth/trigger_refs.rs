//! An entity's serialized trigger references (`targetTrigger`, `myTrigger`, …: entities.json
//! `"<Type>:<GameObject>"`) resolved to their TriggerDump record's `interestLayers`
//! (components.json `triggers`). A non-null reference without its record fails the truth load.

use serde_json::Value;

use super::prefabs::Prefabs;
use crate::Error;

/// The reference fields read (`entity::trigger_port::prefab_layers`).
pub const FIELDS: [&str; 4] = ["targetTrigger", "myTrigger", "motionTrigger", "DescendingHurtTrigger"];

/// One prefab's non-null [`FIELDS`]: (field, reference, resolved `interestLayers`).
#[derive(Debug, Clone, Default)]
pub struct TriggerRefs(pub Vec<(&'static str, String, i32)>);

impl TriggerRefs {
    /// From the prefab's entities.json `fields`, unresolved (layers 0 until [`resolve`]).
    pub fn parse(fields: &Value) -> Self {
        Self(FIELDS.iter().filter_map(|&f| Some((f, fields.get(f)?.as_str()?.to_owned(), 0))).collect())
    }

    /// `field`'s trigger `interestLayers`; `None` when the prefab leaves it null (no trigger).
    pub fn layers(&self, field: &str) -> Option<i32> {
        self.0.iter().find(|(f, ..)| *f == field).map(|&(.., l)| l)
    }
}

/// Fills every prefab's [`TriggerRefs`] from its components.json trigger records: the one whose
/// `$path` ends in the reference's GameObject (and of its type, unless that is `GameObject`).
pub fn resolve(prefabs: &mut Prefabs) -> Result<(), Error> {
    let mut missing = Vec::new();
    for info in prefabs.iter_mut() {
        let (path, triggers) = (&info.path, &info.components.triggers);
        for (field, reference, layers) in &mut info.trigger_refs.0 {
            let (ty, name) = reference.split_once(':').unwrap_or(("", reference.as_str()));
            let hits: Vec<i64> = triggers
                .iter()
                .filter(|t| t.get("$path").and_then(Value::as_str).is_some_and(|p| p.rsplit('/').next() == Some(name)))
                .filter(|t| ty == "GameObject" || t.get("$type").and_then(Value::as_str) == Some(ty))
                .filter_map(|t| t.get("$interestLayers")?.as_i64())
                .collect();
            match hits[..] {
                [l] => *layers = l as i32,
                _ => missing.push(format!("{path} {field} = {reference} ({} records)", hits.len())),
            }
        }
    }
    missing.sort();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!("components.json: trigger records missing (truth predates TriggerDump?): {}", missing.join("; ")).into())
}
