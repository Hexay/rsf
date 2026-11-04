//! `UpdateNetworkGroup` for world entities (players: `player::update_network_group`).

use bevy_ecs::prelude::*;

use super::groups::switch_group;
use super::network::send_network_group_change;
use super::saved::LimitNetworking;
use super::visibility::{NetworkRange, VisibilityGrid};
use super::{Networkable, Transform};
use crate::truth::Prefabs;
use crate::world::WorldInfo;

/// The grid cell of `e`'s position at its prefab's `networkRange`.
pub fn grid_group(world: &World, e: Entity) -> u32 {
    let pos = world.get::<Transform>(e).map_or(crate::math::Vec3::ZERO, |t| t.position);
    let range = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map_or(NetworkRange::Medium, super::spawn::network_range);
    let terrain = world.resource::<WorldInfo>().height.height(pos.x, pos.z);
    world.resource::<VisibilityGrid>().group_id(pos, terrain, range)
}

/// port: BaseNetworkable.UpdateNetworkGroup — a root, unlimited entity in a grid cell moves to
/// its position's cell (`GroupChange` to the new cell, `EntityDestroy` to viewers that lose it).
/// Parented, limited (Limbo) and special-group entities keep theirs.
pub fn update_world_entity_group(world: &mut World, e: Entity) {
    super::network::group_update_ran(world, e);
    let Some(net) = world.get::<Networkable>(e) else {
        return;
    };
    let Some(old) = net.group else { return };
    if world.resource::<VisibilityGrid>().is_special(old)
        || world.get::<LimitNetworking>(e).is_some()
        || world.get::<super::player::Player>(e).is_some()
        || world.get::<crate::base::slots::Child>(e).is_some()
        || super::held::owner_player(world, e).is_some()
    {
        return;
    }
    let group = grid_group(world, e);
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
        children_follow(world, e, group);
    }
}

/// port: BaseNetworkable.OnNetworkGroupChange — slot children (an associated entity riding a
/// dropped item, a lock in a box) inherit the new group: `net.SwitchGroup`, no `GroupChange`.
fn children_follow(world: &mut World, e: Entity, group: u32) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else {
        return;
    };
    for child in crate::base::slots::children_of(world, id) {
        switch_group(world, child, group);
    }
}
