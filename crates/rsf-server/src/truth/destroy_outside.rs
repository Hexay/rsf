//! `destroyoutsidemonument.json` (truth `destroyoutside`, tools/truth DestroyOutsideDump): the `checkEvery` of each
//! prefab's `DestroyOutsideMonument`, into [`super::fields::Fields::destroy_outside_every`].

use serde_json::Value;

use super::prefabs::Prefabs;
use crate::Error;

pub const FILE: &str = "destroyoutsidemonument.json";

/// Sets the period of every prefab whose component is enabled on an active node (its OnEnable runs on an instance).
pub fn apply(prefabs: &mut Prefabs, json: &str) -> Result<(), Error> {
    let bad = |m: &str| format!("{FILE}: {m}");
    let root: Value = serde_json::from_str(json).map_err(|e| bad(&e.to_string()))?;
    for (path, p) in root["prefabs"].as_object().ok_or_else(|| bad("no prefabs"))? {
        let id = p["prefabID"].as_u64().ok_or_else(|| bad(&format!("{path}: no prefabID")))? as u32;
        let on = |c: &&Value| c["enabled"].as_bool() == Some(true) && c["active"].as_bool() == Some(true);
        let live: Vec<&Value> = p["components"].as_array().into_iter().flatten().filter(on).collect();
        let [c] = live[..] else {
            if live.is_empty() {
                continue;
            }
            return Err(bad(&format!("{path}: {} live components, one expected", live.len())).into());
        };
        if c["baseCombatEntity"].as_str() != Some("") {
            return Err(bad(&format!("{path}: baseCombatEntity is not the root")).into());
        }
        let every = c["checkEvery"].as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map(f32::from_bits);
        let every = every.ok_or_else(|| bad(&format!("{path}: no checkEvery")))?;
        if let Some(info) = prefabs.get_mut(id) {
            info.fields.destroy_outside_every = Some(every);
        }
    }
    Ok(())
}
