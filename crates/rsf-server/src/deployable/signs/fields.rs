//! The serialized prefab fields this family reads (paintable frame counts, image limits,
//! cooldowns), from `<rsf.truth>/entities.json`, read once on first use. A missing dump leaves
//! every field at its C# initializer.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde_json::Value;

use crate::entity::Networkable;

/// The family's classes whose prefab fields are kept.
const CLASSES: &[&str] = &[
    "Signage",
    "PhotoFrame",
    "SprayCan",
    "FishMount",
    "DeployedFigurine",
    "WantedPoster",
];

#[derive(Resource, Default)]
pub struct SignFields(HashMap<u32, Value>);

fn load(world: &World) -> SignFields {
    let Some(dir) = world.get_resource::<crate::config::ServerConfig>().map(|c| c.truth.clone()) else {
        return SignFields::default();
    };
    let Ok(text) = std::fs::read_to_string(dir.join("entities.json")) else {
        return SignFields::default();
    };
    let Ok(Value::Array(all)) = serde_json::from_str::<Value>(&text) else {
        return SignFields::default();
    };
    let mut map = HashMap::new();
    for mut e in all {
        let keep = e["typeChain"]
            .as_array()
            .is_some_and(|c| c.iter().any(|t| t.as_str().is_some_and(|t| CLASSES.contains(&t))));
        if let (true, Some(id)) = (keep, e["prefabID"].as_u64()) {
            map.insert(id as u32, e["fields"].take());
        }
    }
    SignFields(map)
}

/// The prefab field `name` of `e`, if the dump has it.
pub fn field(world: &mut World, e: Entity, name: &str) -> Option<Value> {
    if world.get_resource::<SignFields>().is_none() {
        let f = load(world);
        world.insert_resource(f);
    }
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<SignFields>().0.get(&id)?.get(name).cloned()
}

pub fn f32_or(world: &mut World, e: Entity, name: &str, default: f32) -> f32 {
    field(world, e, name).and_then(|v| v.as_f64()).map_or(default, |v| v as f32)
}

pub fn i32_or(world: &mut World, e: Entity, name: &str, default: i32) -> i32 {
    field(world, e, name).and_then(|v| v.as_i64()).map_or(default, |v| v as i32)
}

pub fn str_or(world: &mut World, e: Entity, name: &str, default: &str) -> String {
    field(world, e, name).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| default.to_owned())
}

/// `paintableSources.Length`.
pub fn paintable_sources(world: &World, e: Entity) -> usize {
    crate::deployable::ctx::prefab(world, e).and_then(|p| p.fields.base.paintable_sources).unwrap_or(0)
}
