//! An AutoTurret's remote-control identifier: kept in its record's `rcEntity`, which only the disk save writes
//! (`io::turret::save`).

use bevy_ecs::prelude::*;
use rsf_deploy::cctv::valid;
use rsf_proto::generated::protobuf::RCEntity;

use super::can_build;
use super::cctv::find_by_id;
use crate::base::flags::ON;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::io::turret::is_authed;

/// port: AutoTurret.GetIdentifier
#[crate::probe::hit]
pub fn identifier(world: &World, e: Entity) -> String {
    world.get::<Restored>(e).and_then(|r| r.0.rc_entity.as_ref()?.identifier.clone()).unwrap_or_default()
}

/// port: AutoTurret.CanChangeID → CanChangeSettings
#[crate::probe::hit]
fn can_change_id(world: &World, e: Entity, player: Entity) -> bool {
    is_authed(world, e, ctx::userid(world, player)) && can_build(world, player) && !ctx::has(world, e, ON)
}

/// port: AutoTurret.UpdateIdentifier
#[crate::probe::hit]
fn update_identifier(world: &mut World, e: Entity, new: &str) {
    if !find_by_id(world, new) {
        store(world, e, new);
    }
    ctx::update(world, e);
}

/// The `rcIdentifier` write alone; false when `e` has no record to keep it in.
pub(crate) fn store(world: &mut World, e: Entity, new: &str) -> bool {
    let Some(mut r) = world.get_mut::<Restored>(e) else { return false };
    r.0.rc_entity.get_or_insert_with(|| Box::new(RCEntity::default())).identifier = Some(new.to_owned());
    true
}

/// port: AutoTurret.SetID
#[crate::probe::hit]
fn set_id(world: &mut World, rpc: &Rpc, bypass: bool) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let (old, new) = (r.string().or_kick(rpc)?, r.string().or_kick(rpc)?);
    let e = rpc.target;
    if (can_change_id(world, e, rpc.player) || bypass) && (old.is_empty() || valid(&old)) && valid(&new) && old == identifier(world, e) {
        update_identifier(world, e, &new);
    }
    Ok(())
}

/// port: AutoTurret.Server_SetID
#[crate::probe::hit]
pub fn server_set_id(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    set_id(world, rpc, false)
}

/// port: AutoTurret.Server_AdminUpdateIdentifier
#[crate::probe::hit]
pub fn admin_update_identifier(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !crate::deployable::signs::access::is_admin(world, rpc.player) {
        return Ok(());
    }
    set_id(world, rpc, true)
}

/// port: AutoTurret.SERVER_RequestOpenRCPanel
#[crate::probe::hit]
pub fn request_open_rc_panel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_change_id(world, rpc.target, rpc.player) {
        let args = Args::new().string(&identifier(world, rpc.target));
        ctx::rpc_player(world, rpc.target, rpc.player, "CLIENT_OpenRCPanel", args);
    }
    Ok(())
}
