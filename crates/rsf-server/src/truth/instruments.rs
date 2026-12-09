//! `instruments.json` (truth `instruments`): each instrument prefab's `KeyController` binding
//! `NotePlayedStatName`, into [`super::fields::Fields::note_played_stat`].

use serde_json::Value;

use super::prefabs::Prefabs;
use crate::Error;

pub const FILE: &str = "instruments.json";

/// Sets the stat of every prefab whose `KeyController` names one of its controllers.
pub fn apply(prefabs: &mut Prefabs, json: &str) -> Result<(), Error> {
    let bad = |m: &str| format!("{FILE}: {m}");
    let root: Value = serde_json::from_str(json).map_err(|e| bad(&e.to_string()))?;
    for (path, p) in root.get("prefabs").and_then(Value::as_object).ok_or_else(|| bad("no prefabs"))? {
        let id = p.get("prefabID").and_then(Value::as_u64).ok_or_else(|| bad(&format!("{path}: no prefabID")))?;
        let Some(key) = p.get("keyController").and_then(Value::as_str) else { continue };
        let stat = p
            .get("controllers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|c| c.get("$path").and_then(Value::as_str) == Some(key))
            .and_then(|c| c.get("notePlayedStatName")?.as_str());
        if let (Some(stat), Some(info)) = (stat, prefabs.get_mut(id as u32)) {
            info.fields.note_played_stat = Some(stat.to_owned());
        }
    }
    Ok(())
}
