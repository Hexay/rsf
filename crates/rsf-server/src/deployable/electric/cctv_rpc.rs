//! PoweredRemoteControlEntity's identifier RPCs on `rsf_deploy::cctv` (guards: rpc_surface).

use bevy_ecs::prelude::*;

use super::cctv::{CamEnv, Camera, with_camera};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

fn set_id(world: &mut World, rpc: &Rpc, bypass: bool) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let (old, new) = (r.string().or_kick(rpc)?, r.string().or_kick(rpc)?);
    let player = ctx::net_id(world, rpc.player);
    with_camera(world, rpc.target, |env, cam| rsf_deploy::cctv::set_id(env, cam, player, &old, &new, bypass));
    Ok(())
}

/// port: PoweredRemoteControlEntity.Server_SetID
#[crate::probe::hit]
pub fn server_set_id(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    set_id(world, rpc, false)
}

/// port: PoweredRemoteControlEntity.Server_AdminUpdateIdentifier — admins and developers bypass.
#[crate::probe::hit]
pub fn admin_update_identifier(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !crate::deployable::signs::access::is_admin(world, rpc.player) {
        return Ok(());
    }
    set_id(world, rpc, true)
}

/// port: PoweredRemoteControlEntity.SERVER_RequestOpenRCPanel — `CLIENT_OpenRCPanel(identifier)`
/// to an asker who may change it.
#[crate::probe::hit]
pub fn request_open_rc_panel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(c) = world.get::<Camera>(rpc.target).cloned() else { return Ok(()) };
    let cam = rsf_deploy::cctv::Camera { id: ctx::net_id(world, rpc.target), identifier: c.identifier, is_static: c.is_static };
    let player = ctx::net_id(world, rpc.player);
    if rsf_deploy::cctv::can_change_id(&mut CamEnv(world), &cam, player) {
        ctx::rpc_player(world, rpc.target, rpc.player, "CLIENT_OpenRCPanel", Args::new().string(&cam.identifier));
    }
    Ok(())
}
