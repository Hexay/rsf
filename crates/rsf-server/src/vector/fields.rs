//! A vector's non-saved `state` paths and statics on ours: the `watch::Field`/`watch::Static`
//! registry (vanilla names), plus convars by name. A path with a setter is written; one with only a
//! reader must already hold vanilla's value (prefab constants); anything else skips the vector with
//! the path, which tells the porter the setter to add.

use std::collections::HashMap;
use std::sync::OnceLock;

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use crate::probe::{V, inventory};
use crate::watch::{Field, Static};

/// Node keys the build itself answers (spawn from prefab and pose).
pub const SPAWN_KEYS: &[&str] = &["prefabID", "transform.position", "transform.rotation", "IsDestroyed", "children"];

fn field(path: &str) -> Option<&'static Field> {
    static MAP: OnceLock<HashMap<&'static str, &'static Field>> = OnceLock::new();
    MAP.get_or_init(|| inventory::iter::<Field>().map(|f| (f.path, f)).collect()).get(path).copied()
}

fn static_(path: &str) -> Option<&'static Static> {
    static MAP: OnceLock<HashMap<&'static str, &'static Static>> = OnceLock::new();
    MAP.get_or_init(|| inventory::iter::<Static>().map(|s| (s.path, s)).collect()).get(path).copied()
}

pub fn read(world: &World, e: Entity, path: &str) -> Option<Value> {
    field(path).map(|f| (f.read)(world, e).unwrap_or(V::Null).json())
}

pub fn read_static(world: &World, path: &str) -> Option<Value> {
    static_(path).map(|s| (s.read)(world).json())
}

fn held(got: Value, want: &Value) -> Result<(), String> {
    if &got == want { Ok(()) } else { Err(format!("not settable (ours {got}, vanilla {want})")) }
}

pub fn set(world: &mut World, e: Entity, path: &str, val: &Value) -> Result<(), String> {
    let f = field(path).ok_or("not settable")?;
    match f.set {
        Some(set) => set(world, e, val),
        None => held((f.read)(world, e).unwrap_or(V::Null).json(), val),
    }
}

/// A static or `ConVar.Class.field` (as the console's `class.field`); the convar's bench value
/// goes to `undo`.
pub fn set_static(world: &mut World, path: &str, val: &Value, undo: &mut Vec<(String, String)>) -> Result<(), String> {
    if let Some(s) = static_(path) {
        return match s.set {
            Some(set) => set(world, val),
            None => held((s.read)(world).json(), val),
        };
    }
    let (class, var) = path.strip_prefix("ConVar.").and_then(|p| p.split_once('.')).ok_or("not settable")?;
    let name = format!("{}.{var}", class.to_lowercase());
    let text = match val {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => match rsf_vectors::format::f32_of(val) {
            Some(f) => f.to_string(),
            None => s.clone(),
        },
        v => return Err(format!("convar value {v}")),
    };
    let old = crate::conn::convars::get_or_set(world, &name, None).ok_or_else(|| format!("convar {name} not in ours"))?;
    crate::conn::convars::get_or_set(world, &name, Some(&text));
    undo.push((name, old));
    Ok(())
}

inventory::submit! {
    Field {
        path: "_health",
        read: |w, e| w.get::<crate::combat::hurt::Combat>(e).map(|c| V::F32(c.health)),
        set: Some(|w, e, v| {
            let h = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
            w.get::<crate::combat::hurt::Combat>(e).ok_or("no Combat")?;
            crate::combat::hurt::set_health(w, e, h);
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "_maxHealth",
        read: |w, e| w.get::<crate::combat::hurt::Combat>(e).map(|_| V::F32(crate::privilege::decay::max_health(w, e))),
        set: None,
    }
}

inventory::submit! {
    Field {
        path: "flags",
        read: |w, e| Some(V::Int(crate::base::flags::get(w, e).into())),
        set: Some(|w, e, v| {
            let want = v.as_i64().ok_or("not an int")? as i32;
            let have = crate::base::flags::get(w, e);
            for bit in (0..31).map(|b| 1i32 << b).filter(|b| (want ^ have) & b != 0) {
                crate::base::flags::set_local(w, e, bit, want & bit != 0);
            }
            held(V::Int(crate::base::flags::get(w, e).into()).json(), v)
        }),
    }
}
