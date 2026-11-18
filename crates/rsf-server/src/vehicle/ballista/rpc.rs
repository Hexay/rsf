//! The gun's `[RPC_Server]` handlers behind the generated guards (`BallistaGun.OnRpcMessage`,
//! `Cannon.OnRpcMessage`: CallsPerSecond, then FromMounted or IsVisible + MaxDistance).

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use super::{Gun, ammo, fire, reload};
use crate::entity::rpc_server::{RpcError, calls_per_second};
use crate::truth::StringPool;
use crate::truth::ballista_fields::GunKind;

#[derive(Clone, Copy)]
enum Rpc {
    SwitchAmmoTo,
    ReloadStart,
    CancelReload,
    FireClientProjectile,
    RequestLightFuse,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Guard {
    None,
    FromMounted,
    /// `IsVisible(3)` then `MaxDistance(3)`.
    Near,
}

/// Each RPC's name, `CallsPerSecond` and further guard.
const RPCS: &[(&str, Rpc, u64, Guard)] = &[
    ("SERVER_SwitchAmmoTo", Rpc::SwitchAmmoTo, 5, Guard::None),
    ("SERVER_ReloadStart", Rpc::ReloadStart, 3, Guard::FromMounted),
    ("SERVER_CancelReload", Rpc::CancelReload, 3, Guard::FromMounted),
    ("SERVER_FireClientProjectile", Rpc::FireClientProjectile, 1, Guard::FromMounted),
    ("RequestLightFuse", Rpc::RequestLightFuse, 5, Guard::Near),
];

/// `IsVisible` / `MaxDistance`'s reach for `RequestLightFuse`.
const FUSE_REACH: f32 = 3.0;

fn guard_passes(world: &mut World, player: Entity, target: Entity, id: u32, guard: Guard) -> bool {
    use crate::rpc_surface::{Guard as Attr, guards::test};
    match guard {
        Guard::None => true,
        Guard::FromMounted => super::super::from_mounted(world, target, player),
        Guard::Near => {
            test(world, player, target, id, Attr::IsVisible(FUSE_REACH)) && test(world, player, target, id, Attr::distance(FUSE_REACH))
        }
    }
}

/// A gun's RPC; `false` when the target is no gun or `msg` none of its RPCs (`RequestLightFuse`
/// is a Cannon's and a Mortar's only).
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(kind) = world.get::<Gun>(target).map(|g| g.def.fields.kind) else { return Ok(false) };
    let pool = world.resource::<StringPool>();
    let Some(&(name, rpc, cps, guard)) = RPCS.iter().find(|r| pool.get(r.0) == msg.name_id) else {
        return Ok(false);
    };
    if matches!(rpc, Rpc::RequestLightFuse) && kind == GunKind::Ballista {
        return Ok(false);
    }
    if !calls_per_second(world, player, msg.name_id, cps) || !guard_passes(world, player, target, msg.name_id, guard) {
        tracing::debug!(target: "rsf_server::validate", "{name}: attribute guard");
        return Ok(true);
    }
    match rpc {
        Rpc::SwitchAmmoTo => ammo::switch_ammo_to(world, player, target, &msg.args)?,
        Rpc::ReloadStart => reload::reload_start(world, player, target),
        Rpc::CancelReload => reload::cancel_reload(world, player, target),
        Rpc::FireClientProjectile => fire::fire_client_projectile(world, player, target, &msg.args)?,
        Rpc::RequestLightFuse => fire::request_light_fuse(world, player, target),
    }
    Ok(true)
}
