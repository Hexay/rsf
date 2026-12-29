//! The MLRS's `[RPC_Server]` handlers behind the generated guards (`MLRS.OnRpcMessage`:
//! MaxDistance(3), and InputValidation(Vector3) for the target).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::Mlrs;
use crate::entity::rpc_server::RpcError;
use crate::rpc_surface::dispatch::{conditions, decl_for};
use crate::vehicle::base_vehicle::player_is_mounted;

/// An MLRS RPC; `false` when the target is no MLRS or `msg` none of its RPCs.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if world.get::<Mlrs>(target).is_none() {
        return Ok(false);
    }
    let Some(decl) = decl_for(world, target, msg.name_id).filter(|d| d.class == "MLRS") else {
        return Ok(false);
    };
    if !conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    match decl.method {
        "RPC_SetTargetHitPos" => set_target_hit_pos(world, player, target, msg)?,
        "RPC_Fire_Rockets" => fire_rockets(world, player, target)?,
        "RPC_Open_Rockets" => open(world, player, target, "rocketStoragePrefab"),
        "RPC_Open_Dashboard" => open(world, player, target, "dashboardStoragePrefab"),
        _ => {}
    }
    Ok(true)
}

/// port: MLRS.RPC_SetTargetHitPos — a mounted player's target.
#[crate::probe::hit]
fn set_target_hit_pos(world: &mut World, player: Entity, e: Entity, msg: &RpcMessage) -> Result<(), RpcError> {
    let v = NetReader::new(&msg.args).vector3()?;
    if !player_is_mounted(world, e, player) {
        tracing::debug!(target: "rsf_server::validate", "MLRS SetTargetHitPos: the player is not mounted on it");
        return Ok(());
    }
    let Some(mut m) = world.get::<Mlrs>(e).cloned() else { return Ok(()) };
    super::aim::set_user_target_hit_pos(world, &mut m, rsf_physics::v3(v.x, v.y, v.z));
    world.entity_mut(e).insert(m);
    Ok(())
}

/// port: MLRS.RPC_Fire_Rockets — a mounted player fires.
#[crate::probe::hit]
fn fire_rockets(world: &mut World, player: Entity, e: Entity) -> Result<(), RpcError> {
    if !player_is_mounted(world, e, player) {
        tracing::debug!(target: "rsf_server::validate", "MLRS Fire_Rockets: the player is not mounted on it");
        return Ok(());
    }
    if super::fire::fire(world, e, player) { Ok(()) } else { Err(RpcError::InHandler("RPC_Fire_Rockets")) }
}

/// port: MLRS.RPC_Open_Rockets — the storage's `PlayerOpenLoot`
/// (`BaseVehicle.CanBeLooted`: a dead vehicle is already gone here).
/// port: MLRS.RPC_Open_Dashboard
#[crate::probe::hit]
fn open(world: &mut World, player: Entity, e: Entity, field: &str) {
    let Some(info) = crate::vehicle::prefab(world, e).cloned() else { return };
    match crate::vehicle::loot::child_storage(world, &info, e, field) {
        Some(storage) => {
            crate::loot::panel::player_open_loot(world, player, storage);
        }
        None => tracing::debug!(target: "rsf_server::validate", "{field} loot RPC: no such child"),
    }
}
