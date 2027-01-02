//! A variable scope's zoom level (`ProjectileWeaponMod.serverZoomLevel`), kept in the mod's record.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use crate::deployable::ctx;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;

/// `ProjectileWeaponMod.SetZoomLevel`.
pub const SET_ZOOM_LEVEL: u32 = 3_713_130_066;

/// port: ProjectileWeaponMod.OnRpcMessage
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, e: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if msg.name_id != SET_ZOOM_LEVEL || !ctx::is(world, e, "ProjectileWeaponMod") {
        return Ok(false);
    }
    if crate::rpc_surface::guards::from_owner(world, player, e) {
        let level = NetReader::new(&msg.args).i32().map_err(|_| RpcError::InHandler("SetZoomLevel"))?;
        set_zoom_level(world, e, level);
    } else {
        tracing::debug!(target: "rsf_server::validate", "RPC {}: FromOwner failed", msg.name_id);
    }
    Ok(true)
}

/// port: ProjectileWeaponMod.SetZoomLevel
#[crate::probe::hit]
fn set_zoom_level(world: &mut World, e: Entity, level: i32) {
    let mut ent = world.entity_mut(e);
    if !ent.contains::<Restored>() {
        ent.insert(Restored(Default::default()));
    }
    if let Some(mut r) = ent.get_mut::<Restored>() {
        r.0.projectile_weapon_mod.get_or_insert_default().zoom_level = level;
    }
    crate::entity::network::send_network_update(world, e);
}
