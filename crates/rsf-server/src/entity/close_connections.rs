//! `BaseNetworkable.GetCloseConnections`: the players subscribed to the grid cell around a point.

use bevy_ecs::prelude::*;

use super::bounds::closest_point;
use super::groups::{Groups, SubscriberIndex};
use super::player::Player;
use super::visibility::{NetworkRange, VisibilityGrid};
use crate::math::Vec3;
use crate::world::WorldInfo;

/// port: BaseNetworkable.GetCloseConnections(Vector3,float,List<BasePlayer>) — the subscribers of
/// the cell at `pos` (subscription order) whose bounds (`SqrDistance`) come within `distance`.
/// A player whose subscriptions have not reached the cell yet (just teleported) is not listed.
/// Gotcha: callers' distances are below the Small far distance, so the cell is Small's.
#[crate::probe::hit]
pub fn close_connections(world: &World, pos: Vec3, distance: f32) -> Vec<Entity> {
    let terrain = world.resource::<WorldInfo>().height.height(pos.x, pos.z);
    let group = world.resource::<VisibilityGrid>().group_id(pos, terrain, NetworkRange::Small);
    let index = &world.resource::<SubscriberIndex>().0;
    let at: rsf_physics::Vec3 = pos.into();
    let mut out = Vec::new();
    for conn in world.resource::<Groups>().subscribers(group) {
        let Some(&e) = index.get(conn) else { continue };
        if world.get::<Player>(e).is_none() || out.contains(&e) {
            continue;
        }
        let d = closest_point(world, e, at) - at;
        if d.x * d.x + d.y * d.y + d.z * d.z <= distance * distance {
            out.push(e);
        }
    }
    out
}
