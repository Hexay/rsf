//! Constants: an entity field no vanilla code writes past a ctor reads as its prefab's truth value
//! (entities.json) when serialized, else its ctor's literal, for a path no hand registration reads
//! on the entity (research/emit/FIELDS.md § Kind). Both tables are generated from IL.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use bevy_ecs::prelude::{Entity, World};
use serde_json::{Map, Value};

use crate::probe::V;

include!("../generated/field_paths.rs");

fn constant(ty: &str, field: &str) -> bool {
    static SET: OnceLock<HashSet<(&'static str, &'static str)>> = OnceLock::new();
    SET.get_or_init(|| CONSTANTS.iter().copied().collect()).contains(&(ty, field))
}

/// The constant fields of a prefab whose class chain is `chain`, out of its entities.json `fields`.
pub fn of(chain: &[String], fields: &Value) -> Arc<Map<String, Value>> {
    let Some(all) = fields.as_object() else { return Arc::default() };
    // truth's chain stops at BaseEntity
    let types =chain.iter().map(String::as_str).chain(["BaseNetworkable"]);
    let kept = all.iter().filter(|(f, _)| types.clone().any(|t| constant(t, f))).map(|(f, v)| (f.clone(), v.clone()));
    Arc::new(kept.collect())
}

fn ctor_literal(ty: &str, field: &str) -> Option<&'static str> {
    static MAP: OnceLock<HashMap<(&'static str, &'static str), &'static str>> = OnceLock::new();
    MAP.get_or_init(|| CTOR.iter().map(|&(t, f, v)| ((t, f), v)).collect()).get(&(ty, field)).copied()
}

/// `e`'s constant at `path`, as a vector records it: its prefab's truth value, else the literal its
/// most derived class's ctor stores; None for anything but a plain value.
pub fn read(w: &World, e: Entity, path: &str) -> Option<V> {
    let p = crate::deployable::ctx::prefab(w, e)?;
    if let Some(v) = p.consts.get(path) {
        return value(v);
    }
    let lit = p.chain.iter().map(String::as_str).chain(["BaseNetworkable"]).find_map(|t| ctor_literal(t, path))?;
    serde_json::from_str(lit).ok().map(V::Json)
}

fn value(v: &Value) -> Option<V> {
    let f = |v: &Value| v.as_f64().map(|d| d as f32);
    match v {
        Value::Bool(b) => Some(V::Bool(*b)),
        Value::Number(n) if n.is_f64() => f(v).map(V::F32),
        Value::Number(n) => n.as_i64().map(V::Int),
        // truth writes a non-finite float as its name
        Value::String(s) if matches!(s.as_str(), "Infinity" | "-Infinity" | "NaN") => s.parse().ok().map(V::F32),
        Value::Object(o) => {
            let keys: &[&str] = match o.len() {
                2 => &["x", "y"],
                3 => &["x", "y", "z"],
                _ => return None,
            };
            keys.iter().map(|k| o.get(*k).and_then(f)).collect::<Option<Vec<f32>>>().map(V::Floats)
        }
        _ => None,
    }
}
