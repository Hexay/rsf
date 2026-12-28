//! `BaseNetworkable.GetCloseConnections` / `HasCloseConnections`: the players near a point, among
//! the connections subscribed to the point's grid cell (not every connected player: a
//! subscription lags its player's moves, so a player who just teleported is not listed).

use bevy_ecs::prelude::*;

use super::bounds::closest_point;
use super::groups::{Groups, SubscriberIndex};
use super::player::Player;
use super::visibility::{NetworkRange, VisibilityGrid};
use crate::math::Vec3;
use crate::world::WorldInfo;

/// port: BaseNetworkable.GetGroupForSubscriberChecks
#[crate::probe::hit]
pub fn subscriber_check_group(world: &World, pos: Vec3, distance: f32) -> u32 {
    let grid = world.resource::<VisibilityGrid>();
    let range = [NetworkRange::Small, NetworkRange::Medium].into_iter().find(|&r| distance < grid.far_distance(r)).unwrap_or(NetworkRange::Large);
    let terrain = world.resource::<WorldInfo>().height.height(pos.x, pos.z);
    grid.group_id(pos, terrain, range)
}

/// The subscribed players of `pos`'s check cell whose bounds (`SqrDistance`) come within
/// `distance`, in subscription order. Every subscriber connection is active here (ours subscribes
/// a connection's player once it is in the game).
fn near(world: &World, pos: Vec3, distance: f32) -> impl Iterator<Item = Entity> + '_ {
    near_in(world, subscriber_check_group(world, pos, distance), pos, distance)
}

/// `near` over a given group's subscribers.
pub(super) fn near_in(world: &World, group: u32, pos: Vec3, distance: f32) -> impl Iterator<Item = Entity> + '_ {
    let index = &world.resource::<SubscriberIndex>().0;
    let at: rsf_physics::Vec3 = pos.into();
    world.resource::<Groups>().subscribers(group).iter().filter_map(move |conn| {
        let e = *index.get(conn)?;
        world.get::<Player>(e)?;
        let d = closest_point(world, e, at) - at;
        (d.x * d.x + d.y * d.y + d.z * d.z <= distance * distance).then_some(e)
    })
}

/// port: BaseNetworkable.GetCloseConnections(Vector3,Single,List)
#[crate::probe::hit]
pub fn close_connections(world: &World, pos: Vec3, distance: f32) -> Vec<Entity> {
    let mut out = Vec::new();
    for e in near(world, pos, distance) {
        if !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

/// port: BaseNetworkable.HasCloseConnections(Vector3,Single)
#[crate::probe::hit]
pub fn has_close_connections(world: &World, pos: Vec3, distance: f32) -> bool {
    near(world, pos, distance).next().is_some()
}

/// `group.subscribers`' players, in subscription order.
pub fn group_players(world: &World, group: Option<u32>) -> Vec<Entity> {
    let index = &world.resource::<SubscriberIndex>().0;
    let Some(group) = group else { return Vec::new() };
    world.resource::<Groups>().subscribers(group).iter().filter_map(|c| index.get(c).copied()).collect()
}

/// port: BaseNetworkable.HasCloseConnections(Group,Vector3,Single)
#[crate::probe::hit]
pub fn group_has_close_connections(world: &World, group: Option<u32>, pos: Vec3, distance: f32) -> bool {
    group.is_some_and(|g| near_in(world, g, pos, distance).next().is_some())
}
