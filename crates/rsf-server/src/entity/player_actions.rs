//! `[RPC_Server]` methods of `BasePlayer` a client sends for its own actions, behind the declaration's
//! conditionals (surface.json).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::{lights, player_reports};
use super::rpc_server::RpcError;
use crate::combat::pings;
use crate::rpc_surface::dispatch;
use crate::weapons::{prisoner_hood, restrained};

type Handler = fn(&mut World, Entity, &mut NetReader) -> Result<(), RpcError>;

/// What a client does to another player (`target`); `false` when the call is none of these.
pub fn on_other_player_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = dispatch::decl_for(world, target, msg.name_id).filter(|d| d.class == "BasePlayer") else {
        return Ok(false);
    };
    let run: fn(&mut World, Entity, Entity) = match decl.method {
        "RPC_KeepAlive" => crate::combat::wound_recovery::rpc_keep_alive,
        "RPC_ReqEquipHood" => prisoner_hood::rpc_req_equip_hood,
        "RPC_ReqRemoveHood" => prisoner_hood::rpc_req_remove_hood,
        "RPC_ReqRemoveCuffs" => restrained::rpc_req_remove_cuffs,
        "RPC_ReqDoRestrainedPush" => restrained::rpc_req_do_restrained_push,
        "RPC_ReqForceMountNearest" => crate::vehicle::force_mount::rpc_req_force_mount_nearest,
        "RPC_ReqForceSwapSeat" => crate::vehicle::force_mount::rpc_req_force_swap_seat,
        _ => return Ok(false),
    };
    if dispatch::conditions(world, player, target, decl, msg)? {
        run(world, player, target);
    }
    Ok(true)
}

/// `false` when the call is none of these.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = dispatch::decl_for(world, target, msg.name_id).filter(|d| d.class == "BasePlayer") else {
        return Ok(false);
    };
    let run: Handler = match decl.method {
        "ReqLightToggle" => lights::req_light_toggle,
        "ReqLightToggleEntity" => lights::req_light_toggle_entity,
        "RequestParachuteDeploy" => crate::vehicle::parachute_deploy::request_parachute_deploy,
        "PerformanceReport" => player_reports::performance_report,
        "FogImageUpdate" => player_reports::fog_image_update,
        "Server_AddPing" =>pings::add_ping,
        "Server_RemovePing" => pings::remove_ping,
        "RPC_ReqEquipHood" => |world, player, _| {
            prisoner_hood::rpc_req_equip_hood(world, player, player);
            Ok(())
        },
        _ => return Ok(false),
    };
    if dispatch::conditions(world, player, target, decl, msg)? {
        run(world, player, &mut NetReader::new(&msg.args)).map_err(|_| RpcError::InHandler(decl.method))?;
    }
    Ok(true)
}
