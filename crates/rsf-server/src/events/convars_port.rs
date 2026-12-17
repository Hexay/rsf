//! The event console commands (`heli.call`, `supply.call`, `supply.drop`, `bradley.quickrespawn`,
//! `spawn.cargoshipevent`, `spawn.ch47event`) and `ArgEx.Player`. Wired in `admin::COMMANDS`:
//! `supply.drop`, `spawn.cargoshipevent`, `heli.call`; the rest not yet.

use bevy_ecs::prelude::*;

use crate::console::Arg;
use crate::entity::groups::SubscriberIndex;
use crate::math::Vec3;

/// port: UnityEngine.ArgEx.Player — the connection's player; none from a non-connection source.
#[crate::probe::hit]
pub fn arg_player(world: &World, arg: &Arg) -> Option<Entity> {
    let conn = arg.source.connection()?;
    world.get_resource::<SubscriberIndex>()?.0.get(&conn).copied()
}

/// `CreateEntity(path)` + `Spawn` at the origin.
fn create_and_spawn(world: &mut World, path: &str) -> Option<Entity> {
    super::spawn(world, path, Vec3::ZERO)
}

/// port: ConVar.PatrolHelicopter.call — a player only; the "Helicopter inbound" log is not ported.
#[crate::probe::hit]
pub fn heli_call(world: &mut World, arg: &Arg) {
    if arg_player(world, arg).is_some() {
        create_and_spawn(world, "assets/prefabs/npc/patrol helicopter/patrolhelicopter.prefab");
    }
}

/// port: ConVar.Supply.call — a player only; the "Supply Drop Inbound" log is not ported.
#[crate::probe::hit]
pub fn supply_call(world: &mut World, arg: &Arg) {
    if arg_player(world, arg).is_some() {
        create_and_spawn(world, "assets/prefabs/npc/cargo plane/cargo_plane.prefab");
    }
}

/// port: ConVar.Supply.drop — a cargo plane dropping 10 m over the caller; the "Supply Drop
/// Inbound" log is not ported.
#[crate::probe::hit]
pub fn supply_drop(world: &mut World, arg: &Arg) -> String {
    let at = arg_player(world, arg).and_then(|p| crate::entity::bounds::position(world, p));
    if let Some(at) = at {
        let drop = rsf_physics::v3(at.x, at.y + 10.0, at.z);
        super::spawn_with(world, "assets/prefabs/npc/cargo plane/cargo_plane.prefab", Vec3::ZERO, |world, e| {
            super::cargo_plane::init_drop_position(world, e, drop);
        });
    }
    String::new()
}

/// port: ConVar.Bradley.quickrespawn — kill the spawner's Bradley, then `DoRespawn`.
#[crate::probe::hit]
pub fn bradley_quickrespawn(world: &mut World, arg: &Arg) {
    if arg_player(world, arg).is_none() {
        return;
    }
    let Some(spawned) = world.get_resource::<super::bradley::spawner::LaunchSite>().map(|s| s.spawned) else {
        tracing::warn!("No Spawner");
        return;
    };
    if let Some(b) = spawned.filter(|&b| world.get_entity(b).is_ok()) {
        crate::entity::kill::kill(world, b);
    }
    world.resource_mut::<super::bradley::spawner::LaunchSite>().spawned = None;
    super::bradley::spawner::do_respawn(world);
}

/// port: ConVar.Spawn.cargoshipevent — `TriggeredEventSpawn` before `Spawn`; the reply.
#[crate::probe::hit]
pub fn spawn_cargoshipevent(world: &mut World, _: &Arg) -> String {
    let e = super::spawn_with(world, "assets/content/vehicles/boats/cargoship/cargoshiptest.prefab", Vec3::ZERO, super::triggered_event_spawn);
    if e.is_some() {
        "Cargo ship event has been started".into()
    } else {
        "Couldn't find cargo ship prefab - maybe it has been renamed?".into()
    }
}

/// port: CH47LandingZone.get_HasAnyLandingZones
#[crate::probe::hit]
pub fn has_any_landing_zones(world: &World) -> bool {
    world.get_resource::<super::ch47::data::Ch47Data>().is_some_and(|d| !d.landing_zones.is_empty())
}

/// port: ConVar.Spawn.ch47event — at the caller, `startDist` = arg 0 (300); the reply (none
/// without a player).
#[crate::probe::hit]
pub fn spawn_ch47event(world: &mut World, arg: &Arg) -> Option<String> {
    let player = arg_player(world, arg)?;
    if !has_any_landing_zones(world) {
        return Some("Couldn't find any landing zones for CH47. Not starting the event".into());
    }
    let int = arg.args.int(0, 300);
    let pos = crate::entity::bounds::position(world, player).unwrap_or_default();
    Some(if super::ch47::reinforce::try_call(world, "assets/Prefabs/NPC/CH47/ch47scientists.entity.prefab", pos, int as f32) {
        format!("CH47 event has been started at a distance of {int}m")
    } else {
        "Couldn't start CH47 event".into()
    })
}
