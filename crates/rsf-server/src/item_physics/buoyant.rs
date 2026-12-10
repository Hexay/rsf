//! Which prefabs carry a `Buoyancy` component (`<rsf.truth>/buoyancy.json`, tools/truth) and its
//! `Awake` invoke, with or without PhysX: the sleep check's cadence is lockstep's whatever moves
//! the body. TODO(exact): `CheckSleepState`'s body (it can `Sleep` the Rigidbody) is cadence only.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use bevy_ecs::prelude::*;
use serde_json::Value;

use crate::entity::Networkable;
use crate::truth::Prefabs;

pub const CHECK_SLEEP: &str = "Buoyancy.CheckSleepState";
/// `InvokeRandomized(CheckSleepState, 0.5, 5, 1)`: initial, repeat, random.
pub const CHECK_SLEEP_TIMING: (f32, f32, f32) = (0.5, 5.0, 1.0);

/// Lowercase prefab path → each Buoyancy's GameObject path under the root (`""` = the root).
type Table = HashMap<String, Vec<String>>;

/// buoyancy.json by truth dir, parsed once per process (a leaked table; tests share it).
static LOADED: Mutex<Vec<(PathBuf, &'static Table)>> = Mutex::new(Vec::new());

fn table(world: &World) -> &'static Table {
    let truth = world.resource::<crate::config::ServerConfig>().truth.clone();
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, t)) = loaded.iter().find(|(p, _)| *p == truth) {
        return t;
    }
    let parsed: Table = std::fs::read_to_string(truth.join("buoyancy.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            let prefabs = v.get("prefabs")?.as_object()?;
            Some(prefabs.iter().filter_map(|(k, v)| Some((k.to_lowercase(), paths(v.get("buoyancy")?)?))).collect())
        })
        .unwrap_or_default();
    let t: &'static Table = Box::leak(Box::new(parsed));
    loaded.push((truth, t));
    t
}

fn paths(list: &Value) -> Option<Vec<String>> {
    list.as_array()?.iter().map(|b| Some(b.get("path").and_then(Value::as_str).unwrap_or("").to_owned())).collect()
}

/// `e` carries a Buoyancy whose invoke place `determinism::place` can name: a vehicle's (its
/// `#<net id>`) or one on the root. TODO(exact): a child Buoyancy of a non-vehicle (item drops,
/// an unpacked parachute) needs that child's world position.
pub fn placed_buoyancy(world: &World, e: Entity) -> bool {
    let Some(info) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else { return false };
    table(world).get(&info.path.to_lowercase()).is_some_and(|p| info.is("BaseVehicle") || p.iter().any(String::is_empty))
}

/// port: Buoyancy.Awake — `InvokeRandomized(CheckSleepState, 0.5, 5, 1)`; a restored body's
/// comes from lockstep's start list (no handler exists at load).
#[crate::probe::hit]
pub fn awake(world: &mut World, e: Entity) {
    if placed_buoyancy(world, e) {
        let (initial, repeat, random) = CHECK_SLEEP_TIMING;
        crate::entity::invoke_handler::invoke_randomized(world, e, CHECK_SLEEP, initial, repeat, random);
    }
}
