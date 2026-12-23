//! The corpse each animal and NPC drops, by its serialized reference: `State_Dead.CorpsePrefab`
//! (gen2.json) for a `BaseNPC2`, the entity's own field (entities.json) for the others.

use serde::Deserialize;
use serde_json::Value;

use super::prefabs::{PrefabInfo, Prefabs};
use crate::Error;

pub const FILE: &str = rsf_ai::motion_curves::FILE;

/// The corpse references on an entity's own component (entities.json `fields`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct CorpseFields {
    /// `RidableHorse.corpsePrefab`, `SimpleShark.corpsePrefab`, `FarmableAnimal.CorpsePrefab`, ….
    #[serde(rename = "corpsePrefab", alias = "CorpsePrefab")]
    pub corpse: Option<String>,
    #[serde(rename = "OverrideCorpseMale")]
    pub male: Option<String>,
    #[serde(rename = "OverrideCorpseFemale")]
    pub female: Option<String>,
}

impl CorpseFields {
    pub fn parse(fields: &Value, path: &str) -> Result<Self, Error> {
        if !fields.is_object() {
            return Ok(Self::default());
        }
        Self::deserialize(fields).map_err(|e| format!("entities.json: {path}: corpse fields: {e}").into())
    }
}

/// Fills [`Prefabs::corpses`]. An animal gen2.json lacks, or a corpse entities.json lacks, is an error.
pub fn apply(prefabs: &mut Prefabs, gen2_json: &str) -> Result<(), Error> {
    let root: Value = serde_json::from_str(gen2_json).map_err(|e| format!("{FILE}: {e}"))?;
    let records = root["prefabs"].as_array().ok_or_else(|| format!("{FILE}: no prefabs"))?;
    let mut corpses = rustc_hash::FxHashMap::default();
    for r in records {
        let id = r["prefabID"].as_u64().and_then(|i| u32::try_from(i).ok()).ok_or_else(|| format!("{FILE}: a record without a prefabID"))?;
        let corpse = match r["fsm"]["dead"].get("CorpsePrefab") {
            Some(Value::Null) => None,
            Some(Value::String(path)) => Some(resolve(prefabs, id, path)?),
            _ => return Err(format!("{FILE}: prefab {id} has no State_Dead.CorpsePrefab").into()),
        };
        corpses.insert(id, corpse);
    }
    for p in prefabs.iter() {
        if prefabs.is_animal(p.id) && !corpses.contains_key(&p.id) {
            return Err(format!("{FILE}: no record of the animal {}", p.path).into());
        }
        if let Some(path) = &p.corpse.corpse {
            corpses.insert(p.id, Some(resolve(prefabs, p.id, path)?));
        }
    }
    prefabs.corpses = corpses;
    Ok(())
}

fn resolve(prefabs: &Prefabs, animal: u32, path: &str) -> Result<u32, Error> {
    let of = || prefabs.get(animal).map_or_else(|| animal.to_string(), |p: &PrefabInfo| p.path.clone());
    prefabs.id_of(path).ok_or_else(|| format!("entities.json: no prefab {path}, the corpse of {}", of()).into())
}
