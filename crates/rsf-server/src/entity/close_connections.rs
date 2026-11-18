//! `BaseNetworkable.HasCloseConnections`: a player near a point, among the connections subscribed
//! to the point's grid cell (not every connected player: a subscription lags its player's moves).

use bevy_ecs::prelude::*;

use super::Transform;
use super::groups::{Groups, SubscriberIndex};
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

/// port: BaseNetworkable.HasCloseConnections(Vector3, float) — every subscriber connection is
/// active here (ours subscribes a connection's player once it is in the game).
#[crate::probe::hit]
pub fn has_close_connections(world: &World, pos: Vec3, distance: f32) -> bool {
    let group = subscriber_check_group(world, pos, distance);
    let index = &world.resource::<SubscriberIndex>().0;
    let max = distance * distance;
    world.resource::<Groups>().subscribers(group).iter().any(|c| {
        index.get(c).and_then(|&p| world.get::<Transform>(p)).is_some_and(|t| {
            let (x, y, z) = (t.position.x - pos.x, t.position.y - pos.y, t.position.z - pos.z);
            x * x + y * y + z * z <= max
        })
    })
}
