//! `VehiclePrivilege` (a tugboat's, and as `PlayerBoatPrivilege` a steering wheel's): its list, the RPCs that change it
//! and who it keeps from building. `authorizedPlayers` is the record's `users`.
//! TODO(exact): a `HashSet` seats the next one added in the last removed one's place, the list at its end;
//! `UpdatePrivilegeReceivers` (a boat's `DisplayingBoxStorage`s).

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::Obb;
use rsf_proto::generated::protobuf::PlayerNameID;

use super::cache_port::simple_privilege_is_authed;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::deployable::{Handler, boat_station};
use crate::entity::bounds::world_bounds;
use crate::entity::networkable_port::{NetChildren, get_parent_entity};
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::loot::pickup::can_interact;
use crate::vehicle::Mounted;

/// `GetVehicleBuildingPrivilege`'s reach.
const REACH: f32 = 2.0;

pub fn handler(key: &str) -> Option<Handler> {
    match key {
        "VehiclePrivilege.AddSelfAuthorize" => Some(rpc_add_self_authorize),
        "VehiclePrivilege.AddAuthorize" => Some(rpc_add_authorize),
        "VehiclePrivilege.RemoveSelfAuthorize" => Some(rpc_remove_self_authorize),
        "VehiclePrivilege.ClearList" => Some(rpc_clear_list),
        _ => None,
    }
}

fn edit_users(world: &mut World, privilege: Entity, f: impl FnOnce(&mut Vec<PlayerNameID>)) {
    if let Some(mut r) = world.get_mut::<Restored>(privilege) {
        f(&mut r.0.building_privilege.get_or_insert_with(Default::default).users);
    }
}

/// port: VehiclePrivilege.AddPlayer(BasePlayer)
/// port: VehiclePrivilege.AddPlayer(BasePlayer,UInt64) — never full: no game mode limits team auths.
#[crate::probe::hit]
pub fn add_player(world: &mut World, privilege: Entity, userid: u64) {
    edit_users(world, privilege, |users| {
        if !users.iter().any(|u| u.userid == userid) {
            users.push(PlayerNameID { userid, ..Default::default() });
        }
    });
}

/// port: VehiclePrivilege.AddSelfAuthorize
#[crate::probe::hit]
fn rpc_add_self_authorize(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_interact(world, rpc.player) && can_modify_auth(world, rpc.target, rpc.player) {
        add_player(world, rpc.target, ctx::userid(world, rpc.player));
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: VehiclePrivilege.AddAuthorize — `SupportFriendListAdd` is false on a player boat's.
#[crate::probe::hit]
fn rpc_add_authorize(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let friends = !ctx::is(world, rpc.target, "PlayerBoatPrivilege");
    if friends
        && can_interact(world, rpc.player)
        && simple_privilege_is_authed(world, rpc.target, rpc.player)
        && can_modify_auth(world, rpc.target, rpc.player)
    {
        let id = rpc.read().u64().or_kick(rpc)?;
        add_player(world, rpc.target, id);
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: VehiclePrivilege.RemoveSelfAuthorize
#[crate::probe::hit]
fn rpc_remove_self_authorize(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_interact(world, rpc.player) && can_modify_auth(world, rpc.target, rpc.player) {
        let id = ctx::userid(world, rpc.player);
        edit_users(world, rpc.target, |users| users.retain(|u| u.userid != id));
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: VehiclePrivilege.ClearList
#[crate::probe::hit]
fn rpc_clear_list(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_interact(world, rpc.player) && can_modify_auth(world, rpc.target, rpc.player) {
        edit_users(world, rpc.target, Vec::clear);
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: VehiclePrivilege.CanModifyAuth — `OnlyDriverCanModifyAuth` is true on both prefabs.
#[crate::probe::hit]
fn can_modify_auth(world: &World, privilege: Entity, player: Entity) -> bool {
    is_driver(world, privilege, player)
}

/// port: VehiclePrivilege.IsDriver — the parent vehicle's driver, or whoever sits on the parent mountable.
#[crate::probe::hit]
fn is_driver(world: &World, privilege: Entity, player: Entity) -> bool {
    let Some(parent) = get_parent_entity(world, privilege) else { return false };
    let Some(seat) = world.get::<Mounted>(player).map(|m| m.seat) else { return false };
    if ctx::is(world, parent, "BaseVehicle") {
        return crate::vehicle::vehicle_of(world, seat) == Some(parent) && crate::vehicle::is_driver_seat(world, parent, seat);
    }
    ctx::is(world, parent, "BaseMountable") && seat == parent
}

fn first_child(world: &World, e: Entity, class: &str) -> Option<Entity> {
    world.get::<NetChildren>(e)?.0.iter().copied().find(|&c| ctx::is(world, c, class))
}

/// `SteeringWheel.Privilege`, the last one added.
pub fn of_wheel(world: &World, wheel: Entity) -> Option<Entity> {
    world.get::<NetChildren>(wheel)?.0.iter().copied().rfind(|&c| ctx::is(world, c, "PlayerBoatPrivilege"))
}

/// port: BaseVehicle.GetChildPrivilege
/// port: PlayerBoat.GetChildPrivilege — its first steering wheel's.
#[crate::probe::hit]
pub fn get_child_privilege(world: &World, vehicle: Entity) -> Option<Entity> {
    if ctx::is(world, vehicle, "PlayerBoat") {
        return first_child(world, vehicle, "SteeringWheel").and_then(|w| of_wheel(world, w));
    }
    first_child(world, vehicle, "VehiclePrivilege")
}

/// port: BasePlayer.IsBuildingBlockedByVehicle(OBB,Boolean,Single,Boolean) — `GetVehicleBuildingPrivilege` uncached, as every
/// server caller's default: the boat building station around the player, else the first vehicle within 2 m that has one.
#[crate::probe::hit]
pub fn is_building_blocked_by_vehicle(world: &World, player: Entity, obb: &Obb) -> bool {
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return false };
    if let Some(station) = boat_station::get_for_player(world, player) {
        return !boat_station::can_player_build(world, station, player);
    }
    let radius = REACH + crate::building::geom::magnitude(obb.extents);
    crate::building::vis::entities(world, phys, obb.position, radius, boat_station::BLOCK_MASK)
        .into_iter()
        .filter(|&v| ctx::prefab(world, v).and_then(|p| p.fields.vehicle.as_ref()).is_some_and(|f| f.has_building_privilege))
        .find(|&v| !crate::combat::state::is_dead(world, v) && world_bounds(world, v).is_some_and(|b| obb.sqr_distance(&b).sqrt() <= REACH))
        .and_then(|v| get_child_privilege(world, v))
        .is_some_and(|p| !simple_privilege_is_authed(world, p, player))
}
