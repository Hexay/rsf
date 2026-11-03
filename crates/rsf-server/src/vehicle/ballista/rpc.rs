//! The gun's `[RPC_Server]` handlers behind the generated guards (`BallistaGun.OnRpcMessage`:
//! CallsPerSecond, then FromMounted where declared).

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use super::{Gun, ammo, reload};
use crate::entity::rpc_server::{RpcError, calls_per_second};
use crate::truth::StringPool;

#[derive(Clone, Copy)]
enum Rpc {
    SwitchAmmoTo,
    ReloadStart,
    CancelReload,
}

/// Each RPC's name, `CallsPerSecond` and whether it is `FromMounted`.
const RPCS: &[(&str, Rpc, u64, bool)] = &[
    ("SERVER_SwitchAmmoTo", Rpc::SwitchAmmoTo, 5, false),
    ("SERVER_ReloadStart", Rpc::ReloadStart, 3, true),
    ("SERVER_CancelReload", Rpc::CancelReload, 3, true),
];

/// A gun's RPC; `false` when the target is no gun or `msg` none of these.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if world.get::<Gun>(target).is_none() {
        return Ok(false);
    }
    let pool = world.resource::<StringPool>();
    let Some(&(name, rpc, cps, mounted)) = RPCS.iter().find(|r| pool.get(r.0) == msg.name_id) else {
        return Ok(false);
    };
    if !calls_per_second(world, player, msg.name_id, cps) || mounted && !super::super::from_mounted(world, target, player) {
        tracing::debug!(target: "rsf_server::validate", "{name}: attribute guard");
        return Ok(true);
    }
    match rpc {
        Rpc::SwitchAmmoTo => ammo::switch_ammo_to(world, player, target, &msg.args)?,
        Rpc::ReloadStart => reload::reload_start(world, player, target),
        Rpc::CancelReload => reload::cancel_reload(world, player, target),
    }
    Ok(true)
}
