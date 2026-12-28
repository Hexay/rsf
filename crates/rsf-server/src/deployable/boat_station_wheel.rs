//! Which `BoatBuildingStation` covers a place, and its steering wheel (`cachedSteeringWheel`, on its `Placed`), whose
//! privilege says who may build and demolish there (BoatBuildingStation.cs:805-951).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::{boat_station, ctx, steering_wheel};
use crate::base::flags::ON;
use crate::building::{Cx, Placed, boat_socket};

/// `GetForPosition`'s `Vis.Components` radius.
const AREA_RADIUS: f32 = 4.0;

/// port: BoatBuildingStation.GetForPosition
/// port: BoatBuildingStation.GetForPlayer
#[crate::probe::hit]
pub fn get_for_player(world: &World, player: Entity) -> Option<Entity> {
    let at = crate::entity::bounds::position(world, player)?;
    boat_socket::stations_near(&Cx::new(world)?, at, AREA_RADIUS).into_iter().next()
}

/// port: BoatBuildingStation.GetStationOverlappingPosition — TODO(exact): `serverStations`' grid order between two
/// overlapping areas; ours is the overlap's.
#[crate::probe::hit]
pub fn get_station_overlapping_position(world: &World, p: Vec3, padding: f32) -> Option<Entity> {
    let near = boat_socket::stations_near(&Cx::new(world)?, p, AREA_RADIUS);
    near.into_iter().find(|&s| boat_station::build_area_obb(world, s, padding).is_some_and(|b| b.contains(p)))
}

/// port: BoatBuildingStation.GetSteeringWheel — a killed wheel is null (`OnSteeringWheelRemoved`).
#[crate::probe::hit]
fn get_steering_wheel(world: &World, station: Entity) -> Option<Entity> {
    let wheel = world.get::<Placed>(station)?.boat.cached_wheel?;
    steering_wheel::is_wheel(world, wheel).then_some(wheel)
}

/// port: BoatBuildingStation.OnSteeringWheelPlaced
#[crate::probe::hit]
pub fn set_cached_wheel(world: &mut World, station: Entity, wheel: Option<Entity>) {
    if let Some(mut p) = world.get_mut::<Placed>(station) {
        p.boat.cached_wheel = wheel;
    }
}

/// port: BoatBuildingStation.CanPlayerBuild
#[crate::probe::hit]
pub fn can_player_build(world: &World, station: Entity, player: Entity) -> bool {
    get_steering_wheel(world, station).is_none_or(|w| steering_wheel::is_authed(world, w, player))
}

/// port: BoatBuildingStation.CanPlayerDemolish
#[crate::probe::hit]
pub fn can_player_demolish(world: &World, station: Entity, player: Entity) -> bool {
    get_steering_wheel(world, station).is_some_and(|w| steering_wheel::is_authed(world, w, player))
}

/// port: BoatBuildingStation.RefreshSteeringWheelCache
#[crate::probe::hit]
fn refresh_steering_wheel_cache(world: &mut World, station: Entity) {
    let wheel = boat_station::entities_in_build_area(world, station, 256, 0.0).into_iter().find(|&e| steering_wheel::is_wheel(world, e));
    set_cached_wheel(world, station, wheel);
}

/// port: BoatBuildingStation.PostServerLoad
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, e: Entity) {
    if !boat_station::is_station(world, e) {
        return;
    }
    ctx::cancel(world, e, super::Timer::BoatClearCooldown);
    boat_station::clear_cooldown(world, e);
    if ctx::has(world, e, ON) {
        refresh_steering_wheel_cache(world, e);
    }
}
