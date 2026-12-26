//! Which prefabs carry a `Buoyancy` component (`<rsf.truth>/buoyancy.json`, tools/truth) and its
//! `Awake` invoke, with or without PhysX. The check's body runs on PhysX's bodies only
//! (`physx::buoyancy`); without PhysX it is cadence only.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, quat, v3};
use serde_json::Value;

use crate::entity::Networkable;
use crate::math::unity::transform::Local;
use crate::truth::Prefabs;
use crate::truth::world_bounds::bits;

pub const CHECK_SLEEP: &str = "Buoyancy.CheckSleepState";
/// `InvokeRandomized(CheckSleepState, 0.5, 5, 1)`: initial, repeat, random.
pub const CHECK_SLEEP_TIMING: (f32, f32, f32) = (0.5, 5.0, 1.0);

/// One Buoyancy: its GameObject path under the root (`""` = the root) and the local poses of the
/// nodes from the root down to it (`$nodes`; None in a dump older than that field).
struct Buoy {
    path: String,
    nodes: Option<Vec<Local>>,
}

/// Lowercase prefab path → its Buoyancies in `GetComponentsInChildren` order.
type Table = HashMap<String, Vec<Buoy>>;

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
            Some(prefabs.iter().filter_map(|(k, v)| Some((k.to_lowercase(), buoys(v.get("buoyancy")?)?))).collect())
        })
        .unwrap_or_default();
    let t: &'static Table = Box::leak(Box::new(parsed));
    loaded.push((truth, t));
    t
}

fn buoys(list: &Value) -> Option<Vec<Buoy>> {
    list.as_array()?
        .iter()
        .map(|b| {
            let path = b.get("$path").and_then(Value::as_str).unwrap_or("").to_owned();
            let nodes = b.get("$nodes").and_then(Value::as_array).and_then(|n| n.iter().map(node).collect());
            Some(Buoy { path, nodes })
        })
        .collect()
}

fn node(n: &Value) -> Option<Local> {
    let f = |k: &str, i: usize| bits(n.get(k)?.get(i)?);
    let v = |k: &str| Some::<Vec3>(v3(f(k, 0)?, f(k, 1)?, f(k, 2)?));
    let rotation = quat(f("localRotation", 0)?, f("localRotation", 1)?, f("localRotation", 2)?, f("localRotation", 3)?);
    Some(Local { position: v("localPosition")?, rotation, scale: v("localScale")? })
}

/// A world item's are its world model's; any other entity's its own prefab's. The flag: a vehicle.
fn buoys_of(world: &World, e: Entity) -> Option<(&'static [Buoy], bool)> {
    if let Some(model) = super::world_model::model_of(world, e) {
        let path = world.resource::<crate::truth::StringPool>().name(model);
        return Some((table(world).get(&path.to_lowercase())?, false));
    }
    let info = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))?;
    Some((table(world).get(&info.path.to_lowercase())?, info.is("BaseVehicle")))
}

/// `e`'s one Buoyancy when it sits below the root: its path and the nodes' local poses, root side
/// first. A dump without `$nodes` gives None: that Buoyancy is placed on the root as before.
/// TODO(exact): a world model's own GameObject under the item is missing from the path.
pub fn child(world: &World, e: Entity) -> Option<(&'static str, &'static [Local])> {
    match buoys_of(world, e)?.0 {
        [b] if !b.path.is_empty() => Some((&b.path, b.nodes.as_deref()?)),
        _ => None,
    }
}

/// `e` carries a Buoyancy whose invoke place `determinism::place` can name: a vehicle's (its
/// `#<net id>`), one on the root or a prefab's only one. TODO(exact): a ragdoll's bone Buoyancies
/// (player_corpse_new: root + 8) need their bones' world poses; ours files only the root's.
pub fn placed_buoyancy(world: &World, e: Entity) -> bool {
    buoys_of(world, e).is_some_and(|(p, vehicle)| vehicle || p.len() == 1 || p.iter().any(|b| b.path.is_empty()))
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

/// Lockstep's Buoyancy invokes; false for any other method.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    #[cfg(feature = "physx")]
    {
        use super::physx::buoyancy;
        match method {
            CHECK_SLEEP => buoyancy::check_sleep_state(world, e),
            buoyancy::SLEEP => buoyancy::sleep(world, e),
            buoyancy::WAKE => buoyancy::wake(world, e),
            _ => return false,
        }
        true
    }
    #[cfg(not(feature = "physx"))]
    {
        let _ = (world, e);
        method.starts_with("Buoyancy.")
    }
}
