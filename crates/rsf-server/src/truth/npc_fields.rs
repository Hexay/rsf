//! NPC prefab fields beyond the player's: `ScientistNPC`'s radio chatter and the scientist a
//! `BoatAI` fills its boat with (`spawn_group::boat`).

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NpcFields {
    pub scientist: Option<ScientistFields>,
    /// `BoatAI._scientistPrefab`'s resource path.
    pub boat_scientist: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScientistFields {
    /// `IdleChatterRepeatRange` (x, y).
    pub idle_chatter: (f32, f32),
    /// `radioChatterType == Idle`: SetChatterType(Idle) then never queues chatter.
    pub chatter_idle: bool,
    pub chatter_effects: Vec<String>,
}

pub fn parse(v: &Value, chain: &[String]) -> NpcFields {
    let is = |t: &str| chain.iter().any(|c| c == t);
    let range = v.get("IdleChatterRepeatRange");
    let c = |k: &str, d: f64| range.and_then(|r| r.get(k)).and_then(Value::as_f64).unwrap_or(d) as f32;
    let effects = v.get("RadioChatterEffects").and_then(Value::as_array);
    NpcFields {
        scientist: is("ScientistNPC").then(|| ScientistFields {
            idle_chatter: (c("x", 10.0), c("y", 15.0)),
            chatter_idle: v.get("radioChatterType").and_then(Value::as_str) == Some("Idle"),
            chatter_effects: effects.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
        }),
        boat_scientist: is("BoatAI").then(|| v.get("_scientistPrefab")?.as_str().filter(|s| !s.is_empty()).map(str::to_owned)).flatten(),
    }
}
