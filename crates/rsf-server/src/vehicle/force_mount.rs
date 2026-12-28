//! A cuffed player put on a seat, or moved to another one, by who leads them.

use bevy_ecs::prelude::*;

use super::base_vehicle::vehicle_parent;
use super::modular_car::lock;
use super::{Mounted, mount, prefab, seats};
use crate::combat::{state::is_dead, wounded::is_wounded};
use crate::deployable::ctx::is;
use crate::entity::bounds::{distance, eyes_position, world_frame};
use crate::entity::player::Player;
use crate::entity::player_flags::{is_restrained, is_sleeping};
use crate::math::unity::sqr_magnitude;

const RADIUS: f32 = 2.0;
const REACH: f32 = 3.0;

fn can_be_forced(world: &World, target: Entity) -> bool {
    is_restrained(world, target) && !is_dead(world, target) && !is_sleeping(world, target) && !is_wounded(world, target)
}

/// port: BasePlayer.RPC_ReqForceMountNearest
/// port: BasePlayer.ForceRestrainedMountNearest
#[crate::probe::hit]
pub fn rpc_req_force_mount_nearest(world: &mut World, player: Entity, target: Entity) {
    if world.get::<Mounted>(target).is_some() || !can_be_forced(world, target) {
        return;
    }
    let at = world_frame(world, target).0;
    let mut near = crate::weapons::explosive::radius::vis_entities(world, at, RADIUS, -1);
    near.retain(|&e| is(world, e, "BaseMountable"));
    let sqr = |e: Entity| sqr_magnitude(at - world_frame(world, e).0);
    near.sort_by(|&a, &b| sqr(a).total_cmp(&sqr(b)));
    for seat in near {
        if !forced_mount_allowed(world, seat, target) {
            continue;
        }
        with_lock_access(world, seat, player, target, |world| {
            let res = if is(world, seat, "BaseVehicle") {
                mount::vehicle_attempt_mount(world, target, seat)
            } else {
                mount::attempt_mount(world, target, seat)
            };
            if let Err(e) = res {
                tracing::debug!(target: "rsf_server::validate", "RPC_ReqForceMountNearest: {e:?}");
            }
        });
        if world.get::<Mounted>(target).is_some() {
            break;
        }
    }
}

fn forced_mount_allowed(world: &World, seat: Entity, target: Entity) -> bool {
    prefab(world, seat).and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|v| v.allow_force_mount_when_restrained)
        && vehicle_parent(world, seat).is_none()
        && directly_mountable(world, seat)
        && distance(world, seat, eyes_position(world, target)) <= REACH
        && crate::entity::guards::is_visible(world, seat, target, REACH)
}

/// `DirectlyMountable()` by class.
fn directly_mountable(world: &World, seat: Entity) -> bool {
    if is(world, seat, "SteeringWheel") {
        true
    } else if is(world, seat, "BaseVehicleMountPoint") || is(world, seat, "BaseRagdoll") {
        false
    } else {
        !is(world, seat, "BaseVehicle") || super::base_vehicle::is_vehicle_root(world, seat)
    }
}

/// `run` with `target` on a locked car's whitelist when `player` is; one who wasn't on it leaves it after.
fn with_lock_access(world: &mut World, vehicle: Entity, player: Entity, target: Entity, run: impl FnOnce(&mut World)) {
    let locked = |world: &World| is(world, vehicle, "ModularCar") && lock::has_a_lock(world, vehicle);
    let Some(userid) = world.get::<Player>(target).map(|p| p.userid) else { return };
    let mut remove = false;
    if locked(world) {
        remove = !lock::has_lock_permission(world, vehicle, target);
        if lock::has_lock_permission(world, vehicle, player) {
            lock::try_add_player(world, vehicle, userid);
        }
    }
    run(world);
    if remove && locked(world) {
        lock::try_remove_player(world, vehicle, userid);
    }
}

/// port: BasePlayer.RPC_ReqForceSwapSeat
#[crate::probe::hit]
pub fn rpc_req_force_swap_seat(world: &mut World, player: Entity, target: Entity) {
    let Some(seat) = world.get::<Mounted>(target).map(|m| m.seat) else { return };
    if !can_be_forced(world, target) {
        return;
    }
    let vehicle = if is(world, seat, "BaseVehicle") { Some(seat) } else { vehicle_parent(world, seat) };
    let Some(vehicle) = vehicle else { return };
    with_lock_access(world, vehicle, player, target, |world| {
        let now = crate::determinism::start::time(world);
        seats::swap::swap_seats(world, vehicle, target, 0, now, true);
    });
}
