//! RPCs of held tools whose conditionals come from the game's own declarations (`rpc_surface`).

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use super::{fishing, handcuffs, metal_detector};
use crate::entity::rpc_server::RpcError;
use crate::rpc_surface::dispatch;

type Handler = fn(&mut World, Entity, Entity, &[u8]) -> Result<(), RpcError>;

/// `(world, player, tool, args)` by `Class.Method`.
fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "BaseMetalDetector.RPC_RequestFlag" => metal_detector::request_flag,
        "BaseMetalDetector.SV_SetSweetspotScanning" => metal_detector::set_sweetspot_scanning,
        "Handcuffs.RPC_ReqLock" => super::handcuff_victim::req_lock,
        "Handcuffs.RPC_ReqStartUnlockMiniGame" => handcuffs::req_start,
        "Handcuffs.RPC_ReqCancelUnlockMiniGame" => handcuffs::req_cancel,
        "Handcuffs.RPC_ReqCompleteUnlockMiniGame" => handcuffs::req_complete,
        "BaseFishingRod.Server_RequestCast" => fishing::request_cast,
        "BaseFishingRod.Server_Cancel" => fishing::cancel,
        "BaseFishingRod.Server_OverfishingCheck" => fishing::overfished::overfishing_check,
        "InstantCameraTool.TakePhoto" => super::instant_camera::take_photo,
        "PaintballGun.Server_PaintballColorChanged" => crate::guns::paintball::color_changed,
        "Shield.ServerToggleBlock" => crate::entity::shield::server_toggle_block,
        _ => return None,
    })
}

/// `false` when `msg` is none of them.
pub fn on_rpc(world: &mut World, player: Entity, tool: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = dispatch::decl_for(world, tool, msg.name_id) else { return Ok(false) };
    let Some(run) = handler(decl.key) else { return Ok(false) };
    if dispatch::conditions(world, player, tool, decl, msg)? {
        run(world, player, tool, &msg.args).map_err(|_| RpcError::InHandler(decl.method))?;
    }
    Ok(true)
}
