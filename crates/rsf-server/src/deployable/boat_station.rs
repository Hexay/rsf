//! `BoatBuildingStation`: the static stations deep sea islands spawn (truth `IsStatic`), a
//! deployed station's edit mode, its `EditBoat` / `ClearArea` / `FinishBuilding` RPCs and
//! cooldown, and a station's kill taking its build area. The finished boat: `boat_finish`; its wheel: `boat_station_wheel`.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::boat_finish::finish_building;
use super::boat_station_blockers::has_player_inside_netting_blocker_trigger;
pub use super::boat_station_wheel::{can_player_build, get_for_player, get_station_overlapping_position, set_cached_wheel};
use super::{Handler, Timer, ctx};
use crate::base::flags::{BUSY, ON};
use crate::entity::Transform;
use crate::entity::bounds::transform_rotation;
use crate::entity::rpc_server::RpcError;
use crate::events::cargo::sub_entities_port::get_parent_player_boat;
use crate::vehicle::player_boat_edit;
use crate::math::unity::transform::{Local, local, world_position, world_rotation};

/// `BoatBuildingStation.ServerInit`'s lift: water surface (no waves, no volumes) + 0.57.
const SURFACE_OFFSET: f32 = 0.57;
/// `GetDeployedEntities`' `Vis.Entities` layers: Deployed | Construction.
const DEPLOYED_MASK: i32 = 2_097_408;
/// `BoatBuildingBlock`s' layer (27, Vehicle_Large).
pub const BLOCK_MASK: i32 = 134_217_728;
/// `BoatBuildingStation.EditFinishUseInterval` (server var, default).
pub const EDIT_FINISH_USE_INTERVAL: f32 = 5.0;
/// `AutoClosePlayerCheckInterval` (server var, default): `InvokeRandomized(CheckAutoClose, i, i, i·0.1)`.
const AUTO_CLOSE_INTERVAL: f32 = 150.0;
pub const CHECK_AUTO_CLOSE:&str = "BoatBuildingStation.CheckAutoClose";

/// The station RPCs, by `Class.Method`.
pub fn handler(key: &str) -> Option<Handler> {
    match key {
        "BoatBuildingStation.EditBoat" => Some(rpc_edit_boat),
        "BoatBuildingStation.ClearArea" => Some(rpc_clear_area),
        "BoatBuildingStation.FinishBuilding" => Some(rpc_finish_building),
        _ => None,
    }
}

/// port: BoatBuildingStation.EditBoat (guards IsVisible(3), CallsPerSecond(3)).
/// `SetLastInteractionTime` is left out: only `PrintAllStationsInfo` reads it.
#[crate::probe::hit]
fn rpc_edit_boat(world: &mut World, rpc: &ctx::Rpc) -> Result<(), RpcError> {
    if can_enter_edit_mode(world, rpc.target, rpc.player, true) {
        enter_edit_mode(world, rpc.target);
    } else {
        start_cooldown(world, rpc.target);
    }
    Ok(())
}

/// port: BoatBuildingStation.ClearArea(RPCMessage) (guards IsVisible(3), CallsPerSecond(1)).
#[crate::probe::hit]
fn rpc_clear_area(world: &mut World, rpc: &ctx::Rpc) -> Result<(), RpcError> {
    if can_clear_area(world, rpc.target, rpc.player) {
        clear_area(world, rpc.target);
    } else {
        start_cooldown(world, rpc.target);
    }
    Ok(())
}

/// port: BoatBuildingStation.FinishBuilding(RPCMessage) (guards IsVisible(3), CallsPerSecond(3)).
#[crate::probe::hit]
fn rpc_finish_building(world: &mut World, rpc: &ctx::Rpc) -> Result<(), RpcError> {
    if can_player_build(world, rpc.target, rpc.player) {
        finish_building(world, rpc.target, Some(rpc.player));
    }
    Ok(())
}

/// port: BoatBuildingStation.CanEnterEditMode — `EditEnabled` (server var, default) true.
#[crate::probe::hit]
pub(super) fn can_enter_edit_mode(world: &mut World, e: Entity, player: Entity, send_error_toasts: bool) -> bool {
    if is_on_edit_finish_cooldown(world, e) || has_player_inside_netting_blocker_trigger(world, e) {
        return false;
    }
    match player_boat_edit::vehicles_in_build_area(world, e, -1)[..] {
        [] => true,
        [boat] if ctx::is(world, boat, "PlayerBoat") => {
            player_boat_edit::can_start_editing(world, boat, player, send_error_toasts)
                && player_boat_edit::is_boat_fully_contained(world, e, boat)
        }
        _ => false,
    }
}

/// port: BoatBuildingStation.CanClearArea
#[crate::probe::hit]
fn can_clear_area(world: &mut World, e: Entity, player: Entity) -> bool {
    !is_on_edit_finish_cooldown(world, e) && can_player_build(world, e, player) &&!has_player_in_build_area(world, e)
}

/// port: BoatBuildingStation.HasPlayerInBuildArea — TODO(exact): `BoatBuildingAreaTrigger`'s
/// contents, taken as the connected players whose position is in the build area.
#[crate::probe::hit]
fn has_player_in_build_area(world: &mut World, e: Entity) -> bool {
    let Some(obb) = build_area_obb(world, e, 0.0) else { return false };
    crate::admin::active_players(world)
        .into_iter()
        .filter_map(|p| world.get::<Transform>(p).map(|t| t.position))
        .any(|p| obb.contains(v3(p.x, p.y, p.z)))
}

/// port: BoatBuildingStation.IsOnEditFinishCooldown — `GlobalEditFinishUseInterval` is 0.
#[crate::probe::hit]
pub(super) fn is_on_edit_finish_cooldown(world: &World, e: Entity) -> bool {
    ctx::has(world, e, BUSY)
}

/// port: BoatBuildingStation.EnterEditMode
#[crate::probe::hit]
pub(super) fn enter_edit_mode(world: &mut World, e: Entity) {
    if ctx::has(world, e, ON) {
        return;
    }
    start_cooldown(world, e);
    player_boat_edit::convert_player_boat_to_construction(world, e);
    ctx::set(world, e, ON, true);
    start_auto_close_invoke(world, e);
    un_stick_explosives(world, e);
}

/// port: BoatBuildingStation.StartCooldown
#[crate::probe::hit]
pub(super) fn start_cooldown(world: &mut World, e: Entity) {
    ctx::set(world, e, BUSY, true);
    ctx::invoke(world, e, Timer::BoatClearCooldown, EDIT_FINISH_USE_INTERVAL);
}

/// port: BoatBuildingStation.ClearCooldown
#[crate::probe::hit]
pub fn clear_cooldown(world: &mut World, e: Entity) {
    ctx::set(world, e, BUSY, false);
}

/// port: BoatBuildingStation.StartAutoCloseInvoke
#[crate::probe::hit]
fn start_auto_close_invoke(world: &mut World, e: Entity) {
    crate::entity::invoke_handler::cancel_invoke(world, e, CHECK_AUTO_CLOSE);
    if let Some(mut p) = world.get_mut::<crate::building::Placed>(e) {
        p.boat.auto_close_passes = 0;
    }
    let every = crate::conn::convars::float(world, "boatbuildingstation.autocloseplayercheckinterval", AUTO_CLOSE_INTERVAL);
    crate::entity::invoke_handler::invoke_randomized(world, e, CHECK_AUTO_CLOSE, every, every, every * 0.1);
}

/// port: BoatBuildingStation.StopAutoCloseInvoke
#[crate::probe::hit]
pub(super) fn stop_auto_close_invoke(world: &mut World, e: Entity) {
    crate::entity::invoke_handler::cancel_invoke(world, e, CHECK_AUTO_CLOSE);
}

/// port: BoatBuildingStation.UnStickExplosives — children last to first.
#[crate::probe::hit]
pub(super) fn un_stick_explosives(world: &mut World, e: Entity) {
    for c in stuck_explosives(world, e).into_iter().rev() {
        crate::weapons::explosive::stick::unstick(world, c);
    }
}

/// `children`'s `TimedExplosive`s, in order.
pub(super) fn stuck_explosives(world: &mut World, e: Entity) -> Vec<Entity> {
    let stuck = crate::entity::net_cached::with_query::<(Entity, &crate::weapons::world_object::Parented), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, p)| p.parent == e).map(|(c, _)| c).collect::<Vec<_>>()
    });
    let mut kids = crate::children::links::in_add_order(world, e, stuck);
    kids.retain(|&c| ctx::is(world, c, "TimedExplosive"));
    kids
}

/// port: BoatBuildingStation.ClearArea() — the deployables, then the blocks, each last to first, but not a
/// finished player boat's.
#[crate::probe::hit]
fn clear_area(world: &mut World, e: Entity) {
    let blocks = boat_blocks(world, e);
    let deployed = get_deployed_entities(world, e, 0.0);
    for d in deployed.into_iter().rev().chain(blocks.into_iter().rev()) {
        // An earlier kill can take a later one with it (stability, children).
        if world.get_entity(d).is_ok() && get_parent_player_boat(world, Some(d), false).is_none() {
            crate::entity::kill::kill(world, d);
        }
    }
    start_cooldown(world, e);
}

/// `GetEntitiesInBuildArea<BoatBuildingBlock>(BuildArea, 134217728)`.
pub(super) fn boat_blocks(world: &World, e: Entity) -> Vec<Entity> {
    let mut found = entities_in_build_area(world, e, BLOCK_MASK, 0.0);
    found.retain(|&b| ctx::is(world, b, "BoatBuildingBlock"));
    found
}

/// The `BuildArea` child's local pose (identity rotation) and scale under the station root
/// (vanilla `rsf.dumpnodes`, data/repro/boatstation-area.txt).
const BUILD_AREA_POS: PVec3 = v3(0.0, 2.2, -18.14);
const BUILD_AREA_SCALE: PVec3 = v3(18.0, 10.5, 33.0);

#[crate::probe::hit]
/// port: BoatBuildingStation.ServerInit — TODO(exact): a loaded `On` station's re-entry into edit mode.
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::prefab(world, e).is_some_and(|p| p.is("BoatBuildingStation")) {
        return;
    }
    if world.get_resource::<crate::stability::LoadingSave>().is_some() {
        return super::boat_station_owner::load(world, e);
    }
    if !ctx::prefab(world, e).is_some_and(|p| p.fields.base.boat_station.as_ref().is_some_and(|s| s.is_static)) {
        enter_edit_mode(world, e);
        return;
    }
    let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { return };
    let y = crate::events::cargo::water_surface(world, p.into()) + SURFACE_OFFSET;
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position.y = y;
    }
    crate::entity::colliders::move_colliders(world, e);
    // On, then FinishBuilding; the island's own parts (this frame's) are still its children there and don't count
    let frame = world.resource::<crate::sim::SimTime>().frame;
    let older = |d: &Entity| world.get::<crate::entity::Networkable>(*d).is_some_and(|n| n.creation_frame != frame);
    let busy_area = !boat_blocks(world, e).is_empty() || get_deployed_entities(world, e, 1.5).iter().any(older);
    start_cooldown(world, e);
    ctx::set(world, e, ON, busy_area);
}

/// port: BoatBuildingStation.OnKilled
#[crate::probe::hit]
pub fn on_killed(world: &mut World, e: Entity) {
    let during_wheel_finish = world.get::<crate::building::Placed>(e).is_some_and(|p| p.boat.killed_during_wheel_finish);
    if during_wheel_finish || !ctx::prefab(world, e).is_some_and(|p| p.is("BoatBuildingStation")) {
        return;
    }
    // an off station only stamps its interaction time and cooldown, moot on an entity being killed
    if ctx::has(world, e, ON) {
        finish_building(world, e, None);
    }
    kill_all_boat_building_entities(world, e);
}

/// port: BoatBuildingStation.KillAllBoatBuildingEntities
#[crate::probe::hit]
fn kill_all_boat_building_entities(world: &mut World, e: Entity) {
    let blocks = boat_blocks(world, e);
    let deployed = get_deployed_entities(world, e, 0.0);
    for b in blocks.into_iter().rev() {
        // DieInstantly: Die without a HitInfo, whose OnDied gibs the block
        if world.get_entity(b).is_ok() && !crate::entity::networkable_port::has_parent(world, b) && crate::combat::hurt::die(world, b) {
            crate::entity::kill::kill_mode(world, b, rsf_net::DestroyMode::GIB);
        }
    }
    for d in deployed.into_iter().rev() {
        if world.get_entity(d).is_ok() && !crate::entity::networkable_port::has_parent(world, d) {
            crate::entity::kill::kill(world, d);
        }
    }
}

/// port: BoatBuildingStation.GetDeployedEntities — the build area's entities on the deployed
/// layers, less stations, building blocks and parented ones.
#[crate::probe::hit]
pub fn get_deployed_entities(world: &World, e: Entity, padding: f32) -> Vec<Entity> {
    let is = |d: Entity, t: &str| ctx::prefab(world, d).is_some_and(|p| p.is(t));
    let mut out = entities_in_build_area(world, e, DEPLOYED_MASK, padding);
    out.retain(|&d| {
        !is(d, "BoatBuildingStation") && !is(d, "BuildingBlock") && crate::entity::networkable_port::get_parent_entity(world, d).is_none()
    });
    out
}

pub fn is_station(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "BoatBuildingStation")
}

/// port: BoatBuildingStation.GetEntitiesInBuildArea — `Vis.Entities` over the area OBB, each once.
#[crate::probe::hit]
pub fn entities_in_build_area(world: &World, e: Entity, mask: i32, padding: f32) -> Vec<Entity> {
    let Some(obb) = build_area_obb(world, e, padding) else { return Vec::new() };
    let mut out = Vec::new();
    for owner in crate::events::misc_port::vis_buffer_obb(world, &obb, mask) {
        if let Some(d) = crate::building::vis::entity_of(world, owner)
            && !out.contains(&d)
        {
            out.push(d);
        }
    }
    out
}

/// port: BoatBuildingStation.GetBuildAreaOBB — `OBB(position, lossyScale + 2·padding, rotation)` of
/// the station's `BuildArea` child.
#[crate::probe::hit]
pub fn build_area_obb(world: &World, e: Entity, padding: f32) -> Option<Obb> {
    let root = world.get::<Transform>(e)?.position.into();
    let chain = [local(root, transform_rotation(world, e)), Local { position: BUILD_AREA_POS, rotation: Quat::IDENTITY, scale: BUILD_AREA_SCALE }];
    let (position, rotation) = (world_position(&chain), world_rotation(&chain));
    let arr = |v: PVec3| [v.x, v.y, v.z];
    let vec = |a: [f32; 3]| v3(a[0], a[1], a[2]);
    let a = rsf_io::shared::build_area_obb(arr(position), arr(BUILD_AREA_SCALE), [rotation.x, rotation.y, rotation.z, rotation.w], padding);
    let [x, y, z, w] = a.rotation;
    Some(Obb::new(vec(a.position), PVec3::ONE, Quat { x, y, z, w }, Bounds::from_size(PVec3::ZERO, vec(a.size))))
}
