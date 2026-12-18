//! `deepsea.enterdeepsea` / `deepsea.leavedeepsea` and DeepSeaManager's `MoveToDeepSea` /
//! `MoveToMainIsland` for a player on foot. A vehicle (the mounted one, a vehicle parent, a
//! player boat under a ramp, plank or ladder) and its passengers: TODO(exact), not moved.

use bevy_ecs::prelude::*;

use crate::console::Arg;
use crate::deployable::ctx;
use crate::entity::player::{Player, flags};
use crate::math::Vec3;

/// `DeepSeaBounds.center` at ocean height (`SetToOceanHeight`).
const DEEP_SEA_CENTER: Vec3 = Vec3::new(-5900.0, 0.0, 0.0);

/// port: ConVar.DeepSea.enterdeepsea
#[crate::probe::hit]
pub fn enter_command(world: &mut World, arg: &Arg) -> String {
    let Some(manager) = crate::deep_sea::instance(world) else {
        return "Deep sea not active, run deepsea.createdeepsea first".into();
    };
    if let Some(player) = crate::events::convars_port::arg_player(world, arg).filter(|&p| on_foot(world, p)) {
        move_to_deep_sea(world, manager, player);
    }
    String::new()
}

/// port: ConVar.DeepSea.leavedeepsea
#[crate::probe::hit]
pub fn leave_command(world: &mut World, arg: &Arg) -> String {
    let Some(player) = crate::events::convars_port::arg_player(world, arg) else { return String::new() };
    if !crate::deep_sea::is_entity_inside_deep_sea(world, player) {
        return "Not in the deep sea".into();
    }
    if !on_foot(world, player) {
        return String::new();
    }
    if world.get::<Player>(player).is_some_and(|p| p.parent.is_some()) {
        // TODO(exact): vanilla's SetParent(null, worldPositionStays: true) queues its update; ours sends it at once.
        crate::parent::set_parent(world, player, None);
    }
    if let Some(manager) = crate::deep_sea::instance(world) {
        move_to_main_island(world, manager, player);
    }
    String::new()
}

/// port: ConVar.DeepSea.GetEntityToTeleport — true when it is the player itself.
#[crate::probe::hit]
fn on_foot(world: &World, player: Entity) -> bool {
    if crate::entity::player_flags::get_mounted_vehicle(world, player).is_some() {
        tracing::debug!(target: "rsf_server::validate", "deep sea teleport of a mounted vehicle: not ported");
        return false;
    }
    let parent = world.get::<Player>(player).and_then(|p| p.parent).map(|p| p.entity);
    let carried = parent.is_some_and(|par| {
        ctx::is(world, par, "BaseVehicle")
            || ["SmallRamp", "Plank", "BaseLadder"].iter().any(|t| ctx::is(world, par, t))
                && crate::entity::networkable_port::get_parent_entity(world, par).is_some_and(|b| ctx::is(world, b, "PlayerBoat"))
    });
    if carried {
        tracing::debug!(target: "rsf_server::validate", "deep sea teleport of the player's vehicle: not ported");
    }
    !carried
}

/// port: DeepSeaManager.MoveToDeepSea — for a player on foot: no passengers, so
/// `CachePassengersLocalPosition` / `RestorePlayersLocalPosition` do nothing.
#[crate::probe::hit]
fn move_to_deep_sea(world: &mut World, manager: Entity, player: Entity) {
    if crate::deep_sea::is_entity_inside_deep_sea(world, player) {
        return;
    }
    pre_teleport_player(world, manager, player, true);
    let to = entrance_position(world);
    teleport_entity(world, player, to);
    post_teleport_entity(world, player);
}

/// port: DeepSeaManager.MoveToMainIsland — for a player on foot (see [`move_to_deep_sea`]).
#[crate::probe::hit]
fn move_to_main_island(world: &mut World, manager: Entity, player: Entity) {
    if !crate::deep_sea::is_entity_inside_deep_sea(world, player) {
        return;
    }
    let to = exit_position(world);
    pre_teleport_player(world, manager, player, false);
    teleport_entity(world, player, to);
    post_teleport_entity(world, player);
}

/// port: DeepSeaManager.PreTeleportPlayer
#[crate::probe::hit]
fn pre_teleport_player(world: &mut World, manager: Entity, player: Entity, entering: bool) {
    if world.get::<Player>(player).is_none() {
        return;
    }
    crate::entity::sash::set_player_flag(world, player, flags::RECEIVING_SNAPSHOT, true);
    crate::entity::loading::start_loading(world, player);
    ctx::rpc_player(world, manager, player, "CLIENT_PlayerEnterOrLeaveDeepSea", ctx::Args::new().bool(entering));
    if !crate::entity::player_flags::is_mounted(world, player) {
        crate::entity::respawn::start_sleeping(world, player);
    }
}

/// port: DeepSeaManager.TeleportEntity — a player not mounted: `Teleport`.
#[crate::probe::hit]
fn teleport_entity(world: &mut World, player: Entity, to: Vec3) {
    if !crate::entity::player_flags::is_mounted(world, player) {
        crate::entity::antihack::teleport(world, player, to);
    }
}

/// port: DeepSeaManager.PostTeleportEntity — with no passengers: `UpdateNetworkGroup`,
/// `SendNetworkUpdateImmediate`.
#[crate::probe::hit]
fn post_teleport_entity(world: &mut World, e: Entity) {
    crate::entity::player::update_network_group(world, e);
    ctx::update_now(world, e);
}

/// port: DeepSeaManager.GetDeepSeaEntrancePosition — no portals: the deep sea's centre.
#[crate::probe::hit]
fn entrance_position(world: &mut World) -> Vec3 {
    match crate::deep_sea_portals::find_portals(world) {
        // TODO(exact): ConvertInputPositionToOutputPosition + FindUnoccupiedPortalSpawnLocation;
        // this is their last fallback, the exit portal's position.
        Some((_, exit)) => position(world, exit).unwrap_or(DEEP_SEA_CENTER),
        None => {
            tracing::warn!("No entrance/exit portals found in deep sea, defaulting to center of deep sea");
            DEEP_SEA_CENTER
        }
    }
}

/// port: DeepSeaManager.GetDeepSeaExitPosition — no portals: `SpawnHandler.GetSpawnPoint()`.
#[crate::probe::hit]
fn exit_position(world: &mut World) -> Vec3 {
    match crate::deep_sea_portals::find_portals(world) {
        // TODO(exact): the entrance-side portal conversion and spawn search; this is their last
        // fallback, the entrance portal's position.
        Some((entrance, _)) => position(world, entrance).unwrap_or(Vec3::ZERO),
        None => {
            tracing::warn!("No entrance/exit portals found in deep sea, defaulting to spawn beach");
            crate::populate::player_spawn::spawn_point(world).map_or(Vec3::ZERO, |(p, _)| p)
        }
    }
}

fn position(world: &World, e: Entity) -> Option<Vec3> {
    world.get::<crate::entity::Transform>(e).map(|t| t.position)
}
