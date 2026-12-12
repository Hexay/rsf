//! AntiHack's console lines (AntiHack.cs:1733-1770): what vanilla's `Debug.Log*` prints, floats
//! as Mono formats them (`rsf_vectors::cs_format`).

use bevy_ecs::prelude::*;
use rsf_antihack::{AntiHackType, Enforcement, InsideTerrain};

use super::Transform;
use super::player::Player;
use crate::probe::V;

/// `TestInsideTerrain`'s `Debug.Log` on a hit.
pub fn inside_terrain(hit: &InsideTerrain) {
    tracing::info!("{}", hit.log_line());
}

/// EnforceViolations' `antihack.debuglevel >= 1` LogToConsole, before the kick.
pub fn enforcing(world: &mut World, e: Entity, kick: &Enforcement) {
    let level = world
        .get_resource::<crate::conn::convars::ConsoleVars>()
        .and_then(|v| v.get("antihack.debuglevel"))
        .and_then(rsf_vectors::cs_parse::int32)
        .unwrap_or(1);
    if level >= 1 {
        log_to_console(world, e, kick.kind, &kick.message());
    }
}

/// port: AntiHack.LogToConsole(BasePlayer,AntiHackType,string)
#[crate::probe::hit]
fn log_to_console(world: &mut World, e: Entity, kind: AntiHackType, message: &str) {
    let name = to_string(world, e);
    let pos = world.get::<Transform>(e).map_or([0.0; 3], |t| [t.position.x, t.position.y, t.position.z]);
    tracing::warn!("{name} {kind:?}: {message} at {}", rsf_vectors::cs_format::vector3(pos));
}

/// The prefab path of a dynamic collider's owning entity, for the rejection log.
pub fn owner_transform(world: &World, owner: rsf_physics::Owner) -> Option<&super::Transform> {
    let e = *world.get_resource::<super::NetIndex>()?.0.get(&super::NetId(owner))?;
    world.get::<super::Transform>(e)
}

pub fn owner_prefab(world: &World, owner: rsf_physics::Owner) -> &str {
    let prefab = world
        .get_resource::<super::NetIndex>()
        .and_then(|ix| ix.0.get(&super::NetId(owner)))
        .and_then(|&e| world.get::<super::Networkable>(e))
        .map(|n| n.prefab_id);
    match (prefab, world.get_resource::<crate::truth::StringPool>()) {
        (Some(id), Some(pool)) => pool.name(id),
        _ => "",
    }
}

/// port: BasePlayer.ToString — `displayName[userID]` on the server, kept in `_name` from the
/// first call on (vector `data/vectors/server/player-tostring`: a rename still prints the old).
#[crate::probe::hit]
pub fn to_string(world: &mut World, e: Entity) -> String {
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return String::new();
    };
    let p = &mut *p;
    p.to_string_cache.get_or_insert_with(|| format!("{}[{}]", p.name, p.userid)).clone()
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "_name",
        read: |w, e| w.get::<Player>(e).map(|p| p.to_string_cache.clone().map_or(V::Null, V::Str)),
        set: Some(|w, e, v| {
            let cache = match v {
                serde_json::Value::Null => None,
                serde_json::Value::String(s) => Some(s.clone()),
                _ => return Err(format!("not a string: {v}")),
            };
            w.get_mut::<Player>(e).ok_or("no Player")?.to_string_cache = cache;
            Ok(())
        }),
    }
}
