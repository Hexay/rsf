//! A deployed drone's remote-control panel (`RemoteControlEntity`, whose id only the disk save writes).

use bevy_ecs::prelude::*;

use super::turret_rc::identifier;
use crate::base::flags::RESERVED2;
use crate::deployable::ctx::{self, Args, Rpc};
use crate::deployable::signs::access::owner;
use crate::entity::rpc_server::RpcError;

/// port: Drone.CanChangeID
#[crate::probe::hit]
fn can_change_id(world: &World, e: Entity, player: Entity) -> bool {
    owner(world, e) == ctx::userid(world, player) && !ctx::has(world, e, RESERVED2)
}

/// port: RemoteControlEntity.SERVER_RequestOpenRCPanel
#[crate::probe::hit]
pub fn request_open_rc_panel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_change_id(world, rpc.target, rpc.player) {
        // TODO(exact): Drone.OnDeployed takes the id of the picked-up item's text.
        let args = Args::new().string(&identifier(world, rpc.target));
        ctx::rpc_player(world, rpc.target, rpc.player, "CLIENT_OpenRCPanel", args);
    }
    Ok(())
}
