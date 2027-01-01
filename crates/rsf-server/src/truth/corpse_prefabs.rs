//! The corpse each animal and NPC drops, by its serialized reference: `State_Dead.CorpsePrefab`
//! (gen2.json) for a `BaseNPC2`, the entity's own field (entities.json) for the others.

use rsf_ai::animal::dead::{Dead, INTERP};
use rsf_ai::montage::Clip;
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
    /// `HorseCorpse.lootPanelTitle`.
    #[serde(rename = "lootPanelTitle")]
    pub title: Option<String>,
}

impl CorpseFields {
    pub fn parse(fields: &Value, path: &str) -> Result<Self, Error> {
        if !fields.is_object() {
            return Ok(Self::default());
        }
        Self::deserialize(fields).map_err(|e| format!("entities.json: {path}: corpse fields: {e}").into())
    }
}

/// `State_Dead`'s serialized fields.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeadFields {
    static_death_anim: Option<String>,
    forward_motion_death_anim: Option<String>,
    swimming_death_anim: Option<String>,
    ragdoll_when_anim_remaining_time_is_below: f32,
    peaceful_natural_death: bool,
    peaceful_death_settle_time: f32,
    /// `State_ScientistDead` only.
    #[serde(rename = "DeathEffect", default)]
    death_effect: Option<String>,
}

/// The `State_Dead` of one record; `root_motion`: gen2.json's `rootMotion` by name.
fn dead(state: &Value, root_motion: &Value) -> Result<Dead, String> {
    let d = DeadFields::deserialize(state).map_err(|e| format!("State_Dead: {e}"))?;
    let clip = |r: &Option<String>| {
        let Some(r) = r else { return Ok(None) };
        let c = &root_motion[r.strip_prefix("RootMotionData:").unwrap_or(r)]["inPlaceAnimation"];
        match (c["name"].as_str(), c["length"].as_f64()) {
            (Some(name), Some(length)) => Ok(Some(Clip { name: name.to_owned(), length: length as f32 })),
            _ => Err(format!("State_Dead: no inPlaceAnimation of {r}")),
        }
    };
    Ok(Dead {
        static_clip: clip(&d.static_death_anim)?,
        forward_clip: clip(&d.forward_motion_death_anim)?,
        swimming_clip: clip(&d.swimming_death_anim)?,
        ragdoll_below: d.ragdoll_when_anim_remaining_time_is_below,
        interp: INTERP,
        peaceful: d.peaceful_natural_death,
        settle: d.peaceful_death_settle_time,
        effect: d.death_effect,
        anim: None,
    })
}

/// Fills [`Prefabs::corpses`], [`Prefabs::deaths`] and the `State_Dead.LootSpawnSlots` tables of
/// `loot`. An animal gen2.json lacks, or a corpse entities.json lacks, is an error.
pub fn apply(prefabs: &mut Prefabs, loot: &mut super::loot::LootTables, gen2_json: &str) -> Result<(), Error> {
    let root: Value = serde_json::from_str(gen2_json).map_err(|e| format!("{FILE}: {e}"))?;
    let records = root["prefabs"].as_array().ok_or_else(|| format!("{FILE}: no prefabs"))?;
    let (mut corpses, mut deaths) = (rustc_hash::FxHashMap::default(), rustc_hash::FxHashMap::default());
    for r in records {
        let id = r["prefabID"].as_u64().and_then(|i| u32::try_from(i).ok()).ok_or_else(|| format!("{FILE}: a record without a prefabID"))?;
        let corpse = match r["fsm"]["dead"].get("CorpsePrefab") {
            Some(Value::Null) => None,
            Some(Value::String(path)) => Some(resolve(prefabs, id, path)?),
            _ => return Err(format!("{FILE}: prefab {id} has no State_Dead.CorpsePrefab").into()),
        };
        corpses.insert(id, corpse);
        loot.add_dead(id, &r["fsm"]["dead"]).map_err(|e| format!("{FILE}: prefab {id}: {e}"))?;
        deaths.insert(id, dead(&r["fsm"]["dead"], &root["rootMotion"]).map_err(|e| format!("{FILE}: prefab {id}: {e}"))?);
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
    prefabs.deaths = deaths;
    Ok(())
}

fn resolve(prefabs: &Prefabs, animal: u32, path: &str) -> Result<u32, Error> {
    let of = || prefabs.get(animal).map_or_else(|| animal.to_string(), |p: &PrefabInfo| p.path.clone());
    prefabs.id_of(path).ok_or_else(|| format!("entities.json: no prefab {path}, the corpse of {}", of()).into())
}
