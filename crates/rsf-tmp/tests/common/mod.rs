//! Scenario JSON -> `TextState`, and the state back out as the oracle's records (tools/uioracle/tmp/TmpKind.cs).

pub mod fonts;
pub mod record;
pub mod scenario;

use serde_json::Value;

pub fn float(v: &Value) -> f32 {
    match v {
        Value::String(s) => f32::from_bits(u32::from_str_radix(&s[2..], 16).unwrap()),
        _ => v.as_f64().unwrap() as f32,
    }
}

pub fn int(v: &Value) -> i32 {
    i32::try_from(v.as_i64().unwrap()).unwrap()
}

/// The oracle's font exporter writes bools as 0 / 1, the generator as JSON bools.
pub fn flag(v: &Value) -> bool {
    v.as_bool().unwrap_or_else(|| v.as_i64().unwrap() != 0)
}
