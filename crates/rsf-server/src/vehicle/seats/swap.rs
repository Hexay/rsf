//! Seat swaps: `vehicle.swapseats` / `vehicle.swaptoseat` (`ConVar.vehicle.TryMovePlayerToSeat`)
//! → `BaseVehicle.SwapSeats`.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::v3;

use crate::math::unity as u;
use crate::entity::player::Player;
use crate::entity::player_flags::is_restrained;
use crate::vehicle::mount::{anchor_position, mount_player, mounted_on};
use crate::vehicle::{Mounted, base_vehicle, clipping, dismount, engine, prefab, vehicle_of};

/// `BasePlayer.nextSeatSwapTime`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct NextSeatSwap(pub f32);

crate::default_fields!(NextSeatSwap, Player {
    "nextSeatSwapTime" => |n| n.0;
});

/// `BaseVehicle.IsSeatVisible`'s default mask.
const VIS_MASK: i32 = 1_218_511_105;

/// port: ConVar.vehicle.TryMovePlayerToSeat — off cooldown and mounted: the seat's own vehicle,
/// else its vehicle parent, swaps.
#[crate::probe::hit]
pub fn try_move_player_to_seat(world: &mut World, player: Entity, seat: i32) {
    let now = crate::determinism::start::time(world);
    if world.get::<NextSeatSwap>(player).is_some_and(|n| now < n.0) {
        return;
    }
    let Some(mounted) = world.get::<Mounted>(player).map(|m| m.seat) else { return };
    let own = vehicle_of(world, mounted).filter(|&v| v == mounted);
    let Some(vehicle) = own.or_else(|| base_vehicle::vehicle_parent(world, mounted)) else { return };
    swap_seats(world, vehicle, player, seat, false);
}

/// port: BaseVehicle.SwapSeats — the next valid seat after the current one, or the clamped target; then
/// `DismountPlayer(lite)`, `MountPlayer`, `MarkSwapSeat`. A forced restrained player never gets a driver's seat.
#[crate::probe::hit]
pub(in crate::vehicle) fn swap_seats(world: &mut World, vehicle: Entity, player: Entity, target: i32, forced: bool) {
    // `CanSwapSeats`: off for `BaseCardGameEntity` only
    if (!forced && is_restrained(world, player)) || crate::deployable::ctx::is(world, vehicle, "BaseCardGameEntity") {
        return;
    }
    let seats = engine::car::seats(world, vehicle);
    let Some(current) = seats.iter().position(|&s| mounted_on(world, s) == Some(player)) else { return };
    let n = seats.len();
    let valid = |i: usize| {
        !(forced && engine::car::is_driver_seat(world, seats[i]))
            && valid_swap(world, vehicle, player, seats[i])
            && horse_swap_valid(world, vehicle, i)
    };
    let to = if target == -1 {
        (1..=n).map(|i| (current + i) % n).find(|&i| valid(i))
    } else {
        let i = target.mono_clamp(0, n as i32) as usize;
        (i < n && valid(i)).then_some(i)
    };
    let Some(to) = to.filter(|&i| i != current) else { return };
    dismount::dismount_player_lite(world, player, seats[current]);
    let anchor = anchor_position(world, seats[to]).into();
    mount_player(world, player, seats[to], anchor);
    let now = crate::determinism::start::time(world);
    world.entity_mut(player).insert(NextSeatSwap(now + 0.75));
}

/// port: RidableHorse.IsPlayerSeatSwapValid — a double saddle (`Reserved10`) only, never onto
/// mount point 0 (a single saddle's, `Reserved9`); any other vehicle: true.
#[crate::probe::hit]
fn horse_swap_valid(world: &World, vehicle: Entity, to: usize) -> bool {
    use crate::base::flags;
    if !prefab(world, vehicle).is_some_and(|i| i.is("RidableHorse")) {
        return true;
    }
    !flags::has(world, vehicle, flags::RESERVED9) && flags::has(world, vehicle, flags::RESERVED10) && to != 0
}

/// SwapSeats' `IsValidSwap`: free, swappable to, not clipping, visible from the eyes.
fn valid_swap(world: &World, vehicle: Entity, player: Entity, seat: Entity) -> bool {
    mounted_on(world, seat).is_none()
        && crate::vehicle::modular_car::lock::can_swap_to(world, seat, player)
        && !clipping::is_seat_clipping(world, vehicle, seat)
        && is_seat_visible(world, vehicle, seat, player)
}

/// port: BaseVehicle.IsSeatVisible — line of sight from the eyes to the seat 0.15 m up the
/// vehicle; always with `clippingAndVisChecks` off.
#[crate::probe::hit]
pub(in crate::vehicle) fn is_seat_visible(world: &World, vehicle: Entity, seat: Entity, player: Entity) -> bool {
    let checks = prefab(world, vehicle).and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|v| v.clip.checks);
    if !checks {
        return true;
    }
    let (seat_pos, _) = crate::entity::bounds::world_frame(world, seat);
    let (_, rot) = crate::entity::bounds::world_frame(world, vehicle);
    let up = u::rotate(rot, v3(0.0, 1.0, 0.0)) * 0.15;
    let eyes = crate::entity::bounds::eyes_position(world, player);
    world.resource::<crate::physics::Physics>().game().line_of_sight(eyes, seat_pos + up, VIS_MASK, 0.0, 0.0, None)
}
