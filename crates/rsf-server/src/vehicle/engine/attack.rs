//! The attack helicopter's gunner view (`rsf-vehicle` `attack_heli`): its RPCs and a passenger's
//! dismount. Safe zones are not ported (`InSafeZone` false).

use bevy_ecs::prelude::*;

use super::{Engine, with_engine};

fn attack(world: &World, e: Entity) -> bool {
    world.get::<Engine>(e).is_some_and(|en| en.0.heli.attack.is_some())
}

/// `IsPassenger(player)`: mounted on one of the vehicle's non-driver seats.
fn is_passenger(world: &mut World, vehicle: Entity, player: Entity) -> bool {
    let seat = world.get::<crate::vehicle::mount::Mounted>(player).map(|m| m.seat);
    seat.is_some_and(|s| super::car::seats(world, vehicle).contains(&s) && !super::car::is_driver_seat(world, s))
}

/// port: AttackHelicopter.RPC_OpenGunnerView / RPC_CloseGunnerView (`IsVisible(3)`); `false` for
/// another RPC.
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    let pool = world.resource::<crate::truth::StringPool>();
    let open = match name {
        n if n == pool.get("RPC_OpenGunnerView") => true,
        n if n == pool.get("RPC_CloseGunnerView") => false,
        _ => return false,
    };
    if !attack(world, target) {
        return false;
    }
    if !crate::entity::guards::is_visible(world, target, player, 3.0) {
        tracing::debug!(target: "rsf_server::validate", "gunner view RPC: attribute guard");
        return true;
    }
    let passenger = is_passenger(world, target, player);
    with_engine(world, target, |env, v| rsf_vehicle::attack_heli::set_gunner_view(env, v, open, passenger, false));
    true
}

/// `PrePlayerDismount(player, seat)` on the seat's attack helicopter.
pub fn pre_player_dismount(world: &mut World, player: Entity, seat: Entity) {
    let Some(vehicle) = super::engine_of(world, seat).filter(|&v| attack(world, v)) else { return };
    let passenger = is_passenger(world, vehicle, player);
    with_engine(world, vehicle, |env, v| rsf_vehicle::attack_heli::pre_player_dismount(env, v, passenger));
}
