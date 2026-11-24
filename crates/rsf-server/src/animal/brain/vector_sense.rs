//! The sense memory on the bench: `SenseComponent.entitiesWeAreAwareOf` and `recentAttackers` as
//! the tap encodes them (tools/tap ProbeSense.cs): `[[net id, value], …]` in enumeration order, a
//! `VisibilityStatus` as its instance fields by name. The Dictionary's free slots aren't recorded:
//! a rebuilt memory is in slot order with none free.

use rsf_ai::vision::{Dict, Status};
use serde_json::{Map, Value};

use super::Parts;
use crate::probe::V;
use crate::vector::FromValue;

pub const AWARE: &str = "entitiesWeAreAwareOf";
pub const ATTACKERS: &str = "recentAttackers";

type Slot = fn(&mut Status) -> &mut f32;

/// Backing fields of `VisibilityStatus`'s float auto properties, with ours' slot.
const FLOATS: [(&str, Slot); 9] = [
    ("<clarity>k__BackingField", |s| &mut s.clarity),
    ("<timeVisible>k__BackingField", |s| &mut s.time_visible),
    ("<timeNotVisible>k__BackingField", |s| &mut s.time_not_visible),
    ("<timeAwareAndVisible>k__BackingField", |s| &mut s.time_aware_and_visible),
    ("<timeNotAwareAndVisible>k__BackingField", |s| &mut s.time_not_aware_and_visible),
    ("<timeWatched>k__BackingField", |s| &mut s.time_watched),
    ("<timeNotWatched>k__BackingField", |s| &mut s.time_not_watched),
    ("<timeAimedAt>k__BackingField", |s| &mut s.time_aimed_at),
    ("<timeNotAimedAt>k__BackingField", |s| &mut s.time_not_aimed_at),
];

pub fn is_key(field: &str) -> bool {
    field == AWARE || field == ATTACKERS
}

fn entries(v: &Value) -> Result<Vec<(u64, &Value)>, String> {
    let pairs = v.as_array().ok_or_else(|| format!("not an entity-keyed list: {v}"))?;
    pairs
        .iter()
        .map(|p| match p.as_array().map(Vec::as_slice) {
            Some([k, x]) => k.as_u64().map(|k| (k, x)).ok_or_else(|| format!("key not a net id: {k}")),
            _ => Err(format!("not a [key, value] pair: {p}")),
        })
        .collect()
}

fn opt_f64(o: &Map<String, Value>, k: &str) -> Result<Option<f64>, String> {
    match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(x) => f64::from_value(x).map(Some).ok_or_else(|| format!("{k}: not a double: {x}")),
    }
}

fn v3(o: &Map<String, Value>, k: &str) -> Result<[f32; 3], String> {
    let x = o.get(k).ok_or_else(|| format!("no {k}"))?;
    rsf_physics::Vec3::from_value(x).map(|v| [v.x, v.y, v.z]).ok_or_else(|| format!("{k}: not a vector: {x}"))
}

fn status(v: &Value) -> Result<Status, String> {
    let o = v.as_object().ok_or_else(|| format!("not a VisibilityStatus: {v}"))?;
    let mut s = Status::default();
    for (k, slot) in FLOATS {
        let x = o.get(k).ok_or_else(|| format!("no {k}"))?;
        *slot(&mut s) = f32::from_value(x).ok_or_else(|| format!("{k}: not a float: {x}"))?;
    }
    s.is_first_aware = o.get("isFirstAware").and_then(Value::as_bool).ok_or("no isFirstAware")?;
    s.is_camping = o.get("<IsCamping>k__BackingField").and_then(Value::as_bool).ok_or("no IsCamping")?;
    s.last_known = v3(o, "lastKnownPosition")?;
    s.predicted = v3(o, "predictedPosition")?;
    s.last_time_surprised = opt_f64(o, "lastTimeSurprised")?;
    s.last_time_in_water_updated = opt_f64(o, "lastTimeInWaterUpdated")?;
    Ok(s)
}

/// Rebuilds `field` on `p` from its recorded value.
pub fn set(p: &mut Parts, field: &str, v: &Value) -> Result<(), String> {
    if field == AWARE {
        let mut memory = Dict::default();
        for (id, x) in entries(v)? {
            memory.insert(id, status(x)?);
        }
        p.sight.memory = memory;
    } else {
        p.senses.recent_attackers = entries(v)?
            .into_iter()
            .map(|(id, x)| f64::from_value(x).map(|t| (id, t)).ok_or_else(|| format!("{ATTACKERS}: not a double: {x}")))
            .collect::<Result<_, _>>()?;
    }
    Ok(())
}

fn status_json(s: &Status, own: u64, id: u64) -> Value {
    let mut s = s.clone();
    let mut o: Map<String, Value> = FLOATS.iter().map(|(k, slot)| ((*k).to_owned(), V::F32(*slot(&mut s)).json())).collect();
    let opt = |d: Option<f64>| d.map_or(V::Null, V::F64).json();
    o.insert("isFirstAware".into(), Value::Bool(s.is_first_aware));
    o.insert("baseEntity".into(), Value::from(own));
    o.insert("targetEntity".into(), Value::from(id));
    o.insert("lastKnownPosition".into(), V::Floats(s.last_known.to_vec()).json());
    o.insert("predictedPosition".into(), V::Floats(s.predicted.to_vec()).json());
    o.insert("lastTimeInWaterUpdated".into(), opt(s.last_time_in_water_updated));
    o.insert("lastTimeSurprised".into(), opt(s.last_time_surprised));
    // the tap can't encode a WaterInfo? (always null)
    o.insert("<lastWaterInfo>k__BackingField".into(), Value::Null);
    o.insert("<IsCamping>k__BackingField".into(), Value::Bool(s.is_camping));
    Value::Object(o)
}

/// `field` off `p` as the tap records it; `own` = the host's net id (`baseEntity`).
pub fn read(p: &Parts, field: &str, own: u64) -> Value {
    let pairs: Vec<Value> = if field == AWARE {
        p.sight.memory.iter().map(|(id, s)| Value::Array(vec![Value::from(id), status_json(s, own, id)])).collect()
    } else {
        p.senses.recent_attackers.iter().map(|&(id, t)| Value::Array(vec![Value::from(id), V::F64(t).json()])).collect()
    };
    Value::Array(pairs)
}

#[cfg(test)]
mod tests {
    /// A recorded entry (npc-networking-sense r13#5897144, Bear 26278 → Sheep 12684) reads back as recorded.
    #[test]
    fn recorded_status_round_trips() -> Result<(), String> {
        let rec: serde_json::Value = serde_json::from_str(r#"{"<IsCamping>k__BackingField": false, "<clarity>k__BackingField": "0x3f8ae761", "<lastWaterInfo>k__BackingField": null, "<timeAimedAt>k__BackingField": "0x00000000", "<timeAwareAndVisible>k__BackingField": "0x3f817bb2", "<timeNotAimedAt>k__BackingField": "0x42ce0e43", "<timeNotAwareAndVisible>k__BackingField": "0x00000000", "<timeNotVisible>k__BackingField": "0x00000000", "<timeNotWatched>k__BackingField": "0x42ce0e43", "<timeVisible>k__BackingField": "0x4041c84a", "<timeWatched>k__BackingField": "0x00000000", "baseEntity": 26278, "isFirstAware": false, "lastKnownPosition": ["0xc33747a6", "0x426cdc49", "0xc243a3ce"], "lastTimeInWaterUpdated": null, "lastTimeSurprised": "0x4051bf4a6f7db733", "predictedPosition": ["0xc33747a6", "0x426cdc49", "0xc243a3ce"], "targetEntity": 12684}"#)
            .map_err(|e| e.to_string())?;
        let s = super::status(&rec)?;
        assert!(s.is_aware() && s.is_visible());
        assert_eq!(super::status_json(&s, 26278, 12684), rec);
        Ok(())
    }
}
