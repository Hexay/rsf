//! `BasePlayer.RPC_StartClimb`: climbing off a mount onto a nearby surface.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::mount::Mounted;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex};
use crate::rpc_surface::dispatch::{conditions, decl_for};

/// Every RPC passes here; only `RPC_StartClimb` reaches [`start_climb`] (so its hit is that RPC's).
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = decl_for(world, target, msg.name_id).filter(|d| d.key == "BasePlayer.RPC_StartClimb") else {
        return Ok(false);
    };
    start_climb(world, player, target, decl, msg)
}

/// port: BasePlayer.RPC_StartClimb — on any player (no `FromOwner`), for the sender, after
/// `InputValidation(Boolean, Vector3, NetworkableId)`. A parent-relative point on an entity
/// that does not exist is the handler's NullReferenceException (kick); an unmounted sender stops
/// there. TODO the climb itself (line of sight, capsule and no-clip tests, dismount, move,
/// ForcePositionTo / ForcePositionToParentOffset).
#[crate::probe::hit]
fn start_climb(world: &mut World, player: Entity, target: Entity, decl: &crate::rpc_surface::RpcDecl, msg: &RpcMessage) -> Result<bool, RpcError> {
    if !conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    let mut r = NetReader::new(&msg.args);
    let (relative, _point, id) = (r.bool()?, r.vector3()?, r.u64()?);
    if relative && !world.resource::<NetIndex>().0.contains_key(&NetId(id)) {
        return Err(RpcError::InHandler(decl.method));
    }
    let why = if world.get::<Mounted>(player).is_some() { "climb not ported" } else { "not mounted" };
    tracing::debug!(target: "rsf_server::validate", "RPC_StartClimb: {why}");
    Ok(true)
}
