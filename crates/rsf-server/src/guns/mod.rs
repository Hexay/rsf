//! Projectile weapons (`BaseProjectile`) and the projectile reports of their shots: the gun's
//! magazine, firing (`CLProject`), reloading and ammo switching on the held entity; the player's
//! `firedProjectiles` record, `OnProjectileUpdate` / `OnProjectileRicochet` and
//! `OnProjectileAttack` with vanilla's ProjectileHack checks, producing the `HitInfo` that the
//! hurt path (`melee::on_attacked`) applies. See docs/server/COMBAT.md.

pub mod ammo;
pub mod attachments;
pub mod weapon_mod_port;
pub mod attack;
pub mod attack_check;
pub mod broadcast;
pub mod compound_bow;
pub mod eye;
pub mod fire;
pub mod fired;
pub mod impact;
pub mod load;
pub mod los;
pub mod magazine;
pub mod math;
pub mod mods_changed;
pub mod paintball;
pub mod projectile_port;
pub mod reload;
mod scope_zoom;
pub mod server_use;
pub mod snowball_gun;
pub mod update;
mod vector_fields;
pub mod verify;

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use crate::entity::rpc_server::{RpcError, calls_per_second};
use crate::melee::is_active_item;

/// `BaseProjectile` RPCs.
pub const CL_PROJECT: u32 = 3_168_282_921;
pub const RELOAD: u32 = 1_720_368_164;
pub const FRACTIONAL_RELOAD_INSERT: u32 = 240_404_208;
pub const START_RELOAD: u32 = 555_589_155;
pub const SWITCH_AMMO_TO: u32 = 1_918_419_884;
pub const TOGGLE_FIRE_MODE: u32 = 3_327_286_961;
/// `SpinUpWeapon.Server_SetSpinButton`.
pub const SET_SPIN_BUTTON: u32 = 2_014_484_270;
/// `BasePlayer` projectile reports.
pub const ON_PROJECTILE_ATTACK: u32 = 363_681_694;
pub const ON_PROJECTILE_RICOCHET: u32 = 1_500_391_289;
pub const ON_PROJECTILE_UPDATE: u32 = 2_324_190_493;

/// port: BaseProjectile.OnRpcMessage — the gun RPCs on a held `BaseProjectile` (each guarded by
/// `IsActiveItem`; `CLProject` also by `FromOwner`, implied here); `false` when not a gun RPC.
#[crate::probe::hit]
pub fn on_weapon_rpc(
    world: &mut World,
    player: Entity,
    w: Entity,
    msg: &RpcMessage,
) -> Result<bool, RpcError> {
    if scope_zoom::on_rpc(world, player, w, msg)? {
        return Ok(true);
    }
    if msg.name_id == SET_SPIN_BUTTON && crate::autoturret::spin::is_spin_up(world, w) {
        return set_spin_button(world, player, w, msg).map(|()| true);
    }
    if msg.name_id == compound_bow::STRING_HOLD_STATUS && compound_bow::string(world, w).is_some() {
        if crate::rpc_surface::guards::from_owner(world, player, w) {
            let held = NetReader::new(&msg.args).bool().map_err(|_| RpcError::InHandler("RPC_StringHoldStatus"))?;
            compound_bow::rpc_string_hold_status(world, w, held);
        } else {
            tracing::debug!(target: "rsf_server::validate", "RPC {}: FromOwner failed", msg.name_id);
        }
        return Ok(true);
    }
    let ids = [
        CL_PROJECT,
        RELOAD,
        FRACTIONAL_RELOAD_INSERT,
        START_RELOAD,
        SWITCH_AMMO_TO,
        TOGGLE_FIRE_MODE,
    ];
    if !ids.contains(&msg.name_id) || world.get::<magazine::Magazine>(w).is_none() {
        return Ok(false);
    }
    if msg.name_id == TOGGLE_FIRE_MODE && !calls_per_second(world, player, msg.name_id, 2) {
        return Ok(true);
    }
    if !is_active_item(world, player, w) {
        tracing::debug!(target: "rsf_server::validate", "RPC {}: IsActiveItem failed", msg.name_id);
        return Ok(true);
    }
    match msg.name_id {
        CL_PROJECT => fire::cl_project(world, player, w, &msg.args)
            .map_err(|_| RpcError::InHandler("CLProject"))?,
        RELOAD => reload::reload(world, player, w),
        FRACTIONAL_RELOAD_INSERT => reload::fractional_insert(world, player, w),
        START_RELOAD => reload::start_reload(world, player, w),
        SWITCH_AMMO_TO => {
            let itemid = NetReader::new(&msg.args)
                .i32()
                .map_err(|_| RpcError::InHandler("SwitchAmmoTo"))?;
            load::switch_ammo_to(world, player, w, itemid);
        }
        _ => fire::toggle_fire_mode(world, player, w),
    }
    Ok(true)
}

/// port: SpinUpWeapon.OnRpcMessage — `Server_SetSpinButton` (guards `CallsPerSecond(8)`, `IsActiveItem`)
#[crate::probe::hit]
fn set_spin_button(world: &mut World, player: Entity, w: Entity, msg: &RpcMessage) -> Result<(), RpcError> {
    if !calls_per_second(world, player, msg.name_id, 8) {
        return Ok(());
    }
    if !is_active_item(world, player, w) {
        tracing::debug!(target: "rsf_server::validate", "RPC {}: IsActiveItem failed", msg.name_id);
        return Ok(());
    }
    let on = NetReader::new(&msg.args).bool().map_err(|_| RpcError::InHandler("Server_SetSpinButton"))?;
    crate::autoturret::spin::server_set_spin_button(world, w, on);
    Ok(())
}

/// port: BasePlayer.OnRpcMessage — the projectile reports (`FromOwner`: the sender's player);
/// `false` for other RPCs.
#[crate::probe::hit]
pub fn on_player_rpc(
    world: &mut World,
    player: Entity,
    msg: &RpcMessage,
) -> Result<bool, RpcError> {
    let r = match msg.name_id {
        ON_PROJECTILE_ATTACK => attack::on_projectile_attack(world, player, &msg.args)
            .map_err(|_| RpcError::InHandler("OnProjectileAttack")),
        ON_PROJECTILE_UPDATE => update::on_projectile_update(world, player, &msg.args)
            .map_err(|_| RpcError::InHandler("OnProjectileUpdate")),
        ON_PROJECTILE_RICOCHET => update::on_projectile_ricochet(world, player, &msg.args)
            .map_err(|_| RpcError::InHandler("OnProjectileRicochet")),
        _ => return Ok(false),
    };
    r.map(|()| true)
}

/// port: BaseProjectile.ServerCommand (Item.ServerCommand's held-entity half) — `unload_ammo`
/// on the item `uid`'s gun.
#[crate::probe::hit]
pub fn server_command(world: &mut World, player: Entity, uid: u64, command: &str) {
    if command != "unload_ammo" {
        return;
    }
    let held = crate::loot::reach::held_entity(world, player, uid);
    let Some(w) = held.filter(|&w| world.get::<magazine::Magazine>(w).is_some()) else { return };
    let before = world.get::<magazine::Magazine>(w).map(|m| m.contents);
    load::unload_ammo(world, player, w);
    if world.get::<magazine::Magazine>(w).map(|m| m.contents) != before {
        crate::loot::reach::mark_dirty(world, player, uid);
    }
}
