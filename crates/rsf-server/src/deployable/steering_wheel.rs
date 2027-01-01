//! `SteeringWheel` (SteeringWheel.cs:474-690): its deployment, record, code lock RPCs and the station finish it asks for.
//! Its privilege's list: `privilege::vehicle_privilege`; the lock: [`super::boat_lock`].
//! `ServerSteeringRotation` once turned: `vehicle::player_boat_steering`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::ctx::{self, Args, ReadOr, Rpc};
use super::{Handler, boat_finish, boat_lock, boat_station};
use crate::base::flags::{LOCKED, RESERVED17};
use crate::entity::invoke_fixed::{cancel_invoke_fixed_time, invoke_repeating_fixed_time};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::privilege::cache_port::simple_privilege_is_authed;
use crate::privilege::vehicle_privilege::{add_player, of_wheel};

pub fn handler(key: &str) -> Option<Handler> {
    match key {
        "SteeringWheel.RPC_RequestAddLock" => Some(rpc_request_add_lock),
        "SteeringWheel.RPC_TryMountWithKeycode" => Some(rpc_try_mount_with_keycode),
        "SteeringWheel.RPC_RequestNewCode" => Some(rpc_request_new_code),
        "SteeringWheel.ReceiveClientRotation" => Some(crate::vehicle::player_boat_steering::receive_client_rotation),
        "SteeringWheel.RequestFinishBuilding" => Some(request_finish_building),
        "SteeringWheel.RequestFinishBuildingFromWheel" => Some(request_finish_building_from_wheel),
        "SteeringWheel.RequestEditBoat" => Some(request_edit_boat),
        "SteeringWheel.RequestDeployAndEditBoat" => Some(request_deploy_and_edit_boat),
        _ => None,
    }
}

pub fn is_wheel(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "SteeringWheel")
}

/// port: SteeringWheel.ServerInit — a fresh one's `ServerSteeringRotation`; `CreatePrivilege` is `children::spawn`'s.
#[crate::probe::hit(vector = super::boat_vector::server_init_vector)]
pub fn server_init(world: &mut World, e: Entity) {
    if !is_wheel(world, e) {
        return;
    }
    if let Some(b) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_mut()) {
        b.sync_vars = Some(vec![0; 4]);
    }
}

/// port: SteeringWheel.OnDeployed — after the base's.
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, wheel: Entity, player: Entity) {
    if !is_wheel(world, wheel) {
        return;
    }
    auth_player(world, wheel, player);
    let at = crate::entity::bounds::position(world, wheel);
    if let Some(station) = at.and_then(|p| boat_station::get_station_overlapping_position(world, p, 0.0)) {
        boat_station::set_cached_wheel(world, station, Some(wheel));
    }
    ctx::rpc_player(world, wheel, player, "CLIENT_OnDeployed", Args::new());
}

/// port: SteeringWheel.IsAuthed
#[crate::probe::hit]
pub fn is_authed(world: &World, wheel: Entity, player: Entity) -> bool {
    of_wheel(world, wheel).is_some_and(|p| simple_privilege_is_authed(world, p, player))
}

/// port: SteeringWheel.AuthPlayer
#[crate::probe::hit]
fn auth_player(world: &mut World, wheel: Entity, player: Entity) {
    if let Some(p) = of_wheel(world, wheel)
        && !simple_privilege_is_authed(world, p, player)
    {
        add_player(world, p, ctx::userid(world, player));
        ctx::update(world, p);
    }
}

/// port: SteeringWheel.Save — with `PlayerBoatLock.Save`: the code for the disk only.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let code = boat_lock::code(world, e).to_owned();
    // a message taken here is a pooled one: its code as the pool left it
    let m = msg.steering_wheel.get_or_insert_with(|| {
        let mut m = Box::<rsf_proto::generated::protobuf::SteeringWheel>::default();
        m.lock_code = crate::entity::msg_pool::pooled_wheel_code(world);
        m
    });
    m.has_lock = !code.is_empty();
    if info.for_disk {
        m.lock_code = Some(code);
    }
}

/// port: SteeringWheel.AttemptMount — TODO(exact): `ParentBoat.IsDying` is never set here.
#[crate::probe::hit]
pub fn attempt_mount(world: &mut World, wheel: Entity, player: Entity, do_mount_checks: bool) -> Result<(), RpcError> {
    if !boat_lock::has_lock_permission(world, wheel, player) || crate::vehicle::base_vehicle::is_flipped(world, wheel) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: SteeringWheel.AttemptMount");
        return Ok(());
    }
    crate::vehicle::mount::base_attempt_mount(world, player, wheel, do_mount_checks)
}

/// port: SteeringWheel.OnPlayerMounted
/// port: SteeringWheel.OnPlayerDismounted — both after the base's: the boat has a driver, or none.
#[crate::probe::hit]
pub fn rider_changed(world: &mut World, wheel: Entity) {
    if !is_wheel(world, wheel) {
        return;
    }
    let driven = crate::vehicle::mount::mounted_on(world, wheel).is_some();
    if let Some(boat) = crate::events::cargo::sub_entities_port::get_parent_player_boat(world, Some(wheel), false) {
        ctx::set(world, boat, RESERVED17, driven);
    }
    if driven {
        invoke_repeating_fixed_time(world, wheel, CHECK_SEAT_CLIPPING);
    } else {
        cancel_invoke_fixed_time(world, wheel, CHECK_SEAT_CLIPPING);
    }
}

pub const CHECK_SEAT_CLIPPING: &str = "SteeringWheel.CheckSeatClipping";

/// port: SteeringWheel.CheckSeatClipping — under replay pins the dismount is vanilla's.
#[crate::probe::hit]
pub fn check_seat_clipping(world: &mut World, wheel: Entity) {
    if crate::vehicle::mount::mounted_on(world, wheel).is_none() {
        cancel_invoke_fixed_time(world, wheel, CHECK_SEAT_CLIPPING);
    } else if crate::vehicle::clipping::is_seat_clipping(world, wheel, wheel) {
        tracing::debug!(target: "rsf_server::validate", "SteeringWheel.CheckSeatClipping: seat clipping [{wheel:?}]");
        if !crate::vehicle::pins::replaying(world) {
            crate::vehicle::dismount::dismount_all_players(world, wheel);
        }
        cancel_invoke_fixed_time(world, wheel, CHECK_SEAT_CLIPPING);
    }
}

fn sync_locked(world: &mut World, wheel: Entity) {
    let locked = boat_lock::has_a_lock(world, wheel);
    ctx::set(world, wheel, LOCKED, locked);
}

/// port: SteeringWheel.PostServerLoad
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, e: Entity) {
    if is_wheel(world, e) {
        boat_lock::post_server_load(world, e);
        sync_locked(world, e);
    }
}

/// port: SteeringWheel.RPC_RequestAddLock
#[crate::probe::hit]
fn rpc_request_add_lock(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if boat_lock::has_a_lock(world, rpc.target) {
        return Ok(());
    }
    let code = rpc.read().game_string(256).or_kick(rpc)?;
    boat_lock::try_add_a_lock(world, rpc.target, &code, rpc.player);
    sync_locked(world, rpc.target);
    Ok(())
}

/// port: SteeringWheel.RPC_TryMountWithKeycode
#[crate::probe::hit]
fn rpc_try_mount_with_keycode(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let code = rpc.read().game_string(256).or_kick(rpc)?;
    if boat_lock::try_open_with_code(world, rpc.target, rpc.player, &code) {
        auth_player(world, rpc.target, rpc.player);
        crate::vehicle::mount::wants_mount(world, rpc.player, rpc.target)?;
    }
    Ok(())
}

/// port: SteeringWheel.RPC_RequestNewCode
#[crate::probe::hit]
fn rpc_request_new_code(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (wheel, player) = (rpc.target, rpc.player);
    if boat_lock::has_a_lock(world, wheel)
        && crate::loot::pickup::can_interact(world, player)
        && is_authed(world, wheel, player)
        && crate::vehicle::mount::mounted_on(world, wheel) == Some(player)
    {
        let code = rpc.read().game_string(256).or_kick(rpc)?;
        boat_lock::try_change_code(world, wheel, &code, player);
    }
    Ok(())
}

/// TODO(exact): `GetCurrentBoatBuildingStation` is the trigger the player is in; ours, the area over their position.
fn current_station(world: &World, player: Entity) -> Option<Entity> {
    let at = crate::entity::bounds::position(world, player)?;
    boat_station::get_station_overlapping_position(world, at, 0.0)
}

/// port: SteeringWheel.RequestFinishBuilding — without `CanPlayerBuild`, unlike the station's own.
#[crate::probe::hit]
fn request_finish_building(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(station) = current_station(world, rpc.player) {
        boat_finish::finish_building(world, station, Some(rpc.player));
    }
    Ok(())
}

/// port: SteeringWheel.RequestFinishBuildingFromWheel — a deployed station goes with it, back into the player's hands.
#[crate::probe::hit]
fn request_finish_building_from_wheel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (wheel, player) = (rpc.target, rpc.player);
    let Some(station) = current_station(world, player) else { return Ok(()) };
    let is_static = ctx::prefab(world, station).and_then(|p| p.fields.base.boat_station.as_ref()).is_some_and(|s| s.is_static);
    if !boat_finish::finish_building(world, station, Some(player)) || is_static {
        return Ok(());
    }
    if let Some(mut p) = world.get_mut::<crate::building::Placed>(station) {
        p.boat.killed_during_wheel_finish = true;
    }
    crate::entity::kill::kill(world, station);
    if crate::events::cargo::sub_entities_port::get_parent_player_boat(world, Some(wheel), false).is_some() {
        give_station_back(world, wheel, player);
    }
    Ok(())
}

fn give_station_back(world: &mut World, wheel: Entity, player: Entity) {
    use crate::gather::give::{GiveReason, give_item};
    let id = world.resource::<crate::truth::items::ItemDefinitions>().by_name(crate::vehicle::player_boat_deploy::STATION_ITEM).map(|d| d.itemid);
    if let Some(mut item) = id.and_then(|id| crate::item_create::create(world, id, 1)) {
        crate::item_create::set_ownership_by(world, &mut item, player, "ownership.pick_up");
        give_item(world, player, item, GiveReason::PickedUp);
    }
    let effect = ctx::prefab(world, wheel).and_then(|p| p.fields.base.wheel.as_ref()).map(|f| f.finish_building.clone());
    let zero = rsf_physics::Vec3::ZERO;
    crate::combat::effects::run_on(world, &effect.unwrap_or_default(), wheel, 0, zero, zero, 0, 0);
}

/// port: SteeringWheel.RequestDeployAndEditBoat
#[crate::probe::hit]
fn request_deploy_and_edit_boat(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(boat) = crate::events::cargo::sub_entities_port::get_parent_player_boat(world, Some(rpc.target), false) {
        crate::vehicle::player_boat_deploy::deploy_and_edit(world, boat, rpc.player);
    }
    Ok(())
}

/// port: SteeringWheel.RequestEditBoat — a refusal starts no cooldown, unlike the station's own `EditBoat`.
#[crate::probe::hit]
fn request_edit_boat(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(station) = current_station(world, rpc.player)
        && boat_station::can_enter_edit_mode(world, station, rpc.player, true)
    {
        boat_station::enter_edit_mode(world, station);
    }
    Ok(())
}
