//! AntiHack's console lines (AntiHack.cs:1733-1770): what vanilla's `Debug.Log*` prints, floats
//! as Mono formats them (`rsf_vectors::cs_format`).

use bevy_ecs::prelude::*;
use rsf_antihack::{AntiHackType, Enforcement, InsideTerrain};

use super::Transform;
use super::player::Player;

/// `TestInsideTerrain`'s `Debug.Log` on a hit.
pub fn inside_terrain(hit: &InsideTerrain) {
    tracing::info!("{}", hit.log_line());
}

/// EnforceViolations' `antihack.debuglevel >= 1` LogToConsole, before the kick.
pub fn enforcing(world: &World, e: Entity, kick: &Enforcement) {
    let level = world
        .get_resource::<crate::conn::convars::ConsoleVars>()
        .and_then(|v| v.get("antihack.debuglevel"))
        .and_then(rsf_vectors::cs_parse::int32)
        .unwrap_or(1);
    if level >= 1 {
        log_to_console(world, e, kick.kind, &kick.message());
    }
}

/// port: AntiHack.LogToConsole
#[crate::probe::hit]
fn log_to_console(world: &World, e: Entity, kind: AntiHackType, message: &str) {
    let name = world.get::<Player>(e).map_or_else(String::new, to_string);
    let pos = world.get::<Transform>(e).map_or([0.0; 3], |t| [t.position.x, t.position.y, t.position.z]);
    tracing::warn!("{name} {kind:?}: {message} at {}", rsf_vectors::cs_format::vector3(pos));
}

/// The prefab path of a dynamic collider's owning entity, for the rejection log.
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

/// port: BasePlayer.ToString — `displayName[userID]` on the server.
#[crate::probe::hit]
pub fn to_string(p: &Player) -> String {
    format!("{}[{}]", p.name, p.userid)
}
