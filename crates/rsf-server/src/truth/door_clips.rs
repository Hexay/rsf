//! `doorclips.json` (truth `doorpush`): each Door prefab's animator open/close state lengths, into
//! [`super::base_parts::DoorFields`]' `open_clip`/`close_clip`. `open`/`closeAnimLength` are only
//! what the push-box invokes schedule by; the drawbridge's close clip is ≈1 s against its 4.

use serde_json::Value;

use super::prefabs::Prefabs;
use crate::Error;

pub const FILE: &str = "doorclips.json";

/// Sets every listed door's measured clips; a side the dump left out keeps its anim length.
pub fn apply(prefabs: &mut Prefabs, json: &str) -> Result<(), Error> {
    let bad = |m: &str| format!("{FILE}: {m}");
    let rows: Vec<Value> = serde_json::from_str(json).map_err(|e| bad(&e.to_string()))?;
    for row in rows {
        let id = row.get("prefabID").and_then(Value::as_u64).ok_or_else(|| bad("row without prefabID"))?;
        let Some(d) = prefabs.get_mut(id as u32).and_then(|p| p.fields.base.door.as_mut()) else { continue };
        let clip = |k: &str| row.get(k).and_then(Value::as_f64).map(|v| v as f32);
        d.open_clip = clip("open").unwrap_or(d.open_clip);
        d.close_clip = clip("close").unwrap_or(d.close_clip);
    }
    Ok(())
}
