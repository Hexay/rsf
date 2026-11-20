//! The attack helicopter's RPCs (`rsf-vehicle` `attack_heli`; the pod: `rockets`): gunner view,
//! rocket ammo type and reload, a passenger's dismount, and the safe zone flag.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use super::{Engine, with_engine};

fn attack(world: &World, e: Entity) -> bool {
    world.get::<Engine>(e).is_some_and(|en| en.0.heli.attack.is_some())
}

/// `IsPassenger(player)`: mounted on one of the vehicle's non-driver seats.
fn is_passenger(world: &mut World, vehicle: Entity, player: Entity) -> bool {
    let seat = world.get::<crate::vehicle::mount::Mounted>(player).map(|m| m.seat);
    seat.is_some_and(|s| super::car::seats(world, vehicle).contains(&s) && !super::car::is_driver_seat(world, s))
}

/// `GetDriver() == player`
fn is_driver(world: &mut World, vehicle: Entity, player: Entity) -> bool {
    let seats = super::car::seats(world, vehicle);
    seats.into_iter().any(|s| super::car::is_driver_seat(world, s) && crate::vehicle::mount::mounted_on(world, s) == Some(player))
}

/// port: AttackHelicopter.RPC_OpenGunnerView /
/// RPC_TriggerRocketReload (each `IsVisible(3)`); `false` for another RPC.
/// port: AttackHelicopter.RPC_CloseGunnerView
/// port: AttackHelicopter.RPC_SetRocketAmmoType
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> bool {
    let pool = world.resource::<crate::truth::StringPool>();
    let name = msg.name_id;
    let rpc = ["RPC_OpenGunnerView", "RPC_CloseGunnerView", "RPC_SetRocketAmmoType", "RPC_TriggerRocketReload"].into_iter().find(|n| pool.get(n) == name);
    let Some(rpc) = rpc.filter(|_| attack(world, target)) else { return false };
    if !crate::rpc_surface::guards::test(world, player, target, name, crate::rpc_surface::Guard::IsVisible(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "{rpc}: attribute guard");
        return true;
    }
    match rpc {
        "RPC_SetRocketAmmoType" => {
            let Some(t) = msg.args.get(..4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])) else { return true };
            if is_driver(world, target, player) {
                super::rockets::set_ammo_type(world, target, t);
            }
        }
        "RPC_TriggerRocketReload" => {
            if is_driver(world, target, player) {
                let now = crate::determinism::start::time(world);
                super::rockets::start_reload(world, target, now);
            }
        }
        _ => gunner_view(world, target, player, rpc == "RPC_OpenGunnerView"),
    }
    true
}

/// The gunner view RPCs' body, past the `IsVisible` guard (a scenario's `rsf.call` skips it).
pub fn gunner_view(world: &mut World, target: Entity, player: Entity, open: bool) {
    if !attack(world, target) {
        return;
    }
    let passenger = is_passenger(world, target, player);
    let safe = crate::world::safe_zone_trigger::in_safe_zone(world, target);
    with_engine(world, target, |env, v| rsf_vehicle::attack_heli::set_gunner_view(env, v, open, passenger, safe));
}

/// port: AttackHelicopter.EnterTrigger — `Reserved10` = `InSafeZone()`. Ours runs
/// on a safe zone enter/leave only (a vehicle's other triggers don't re-evaluate it).
/// port: AttackHelicopter.LeaveTrigger
#[crate::probe::hit]
pub fn on_safe_zone_change(world: &mut World, e: Entity) {
    if !attack(world, e) {
        return;
    }
    let safe = crate::world::safe_zone_trigger::in_safe_zone(world, e);
    let flag = crate::base::flags::RESERVED10;
    with_engine(world, e, |env, v| {
        let (on, off) = if safe { (flag, 0) } else { (0, flag) };
        rsf_vehicle::env::Env::set_flags(env, v, on, off);
    });
}

/// `PrePlayerDismount(player, seat)` on the seat's attack helicopter.
pub fn pre_player_dismount(world: &mut World, player: Entity, seat: Entity) {
    let Some(vehicle) = super::engine_of(world, seat).filter(|&v| attack(world, v)) else { return };
    let passenger = is_passenger(world, vehicle, player);
    with_engine(world, vehicle, |env, v| rsf_vehicle::attack_heli::pre_player_dismount(env, v, passenger));
}
