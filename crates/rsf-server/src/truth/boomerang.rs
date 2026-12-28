//! `ThrownBoomerang` prefab fields (entities.json); absent ones take the C# initializer's value.

use serde_json::Value;

use super::fields::ref_name;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoomerangFields {
    /// `boomerangItem` (shortname).
    pub item: Option<String>,
    pub time_to_return_on_arc: f32,
    pub seconds_until_start_arc: f32,
    pub lerp_speed: f32,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<BoomerangFields> {
    let f = |key: &str, default: f32| v.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32);
    chain.iter().any(|c| c == "ThrownBoomerang").then(|| BoomerangFields {
        item: v.get("boomerangItem").and_then(Value::as_str).map(|r| ref_name(r).to_owned()),
        time_to_return_on_arc: f("timeToReturnOnArc", 3.0),
        seconds_until_start_arc: f("secondsUntilStartArc", 0.9),
        lerp_speed: f("lerpSpeed", 20.0),
    })
}
