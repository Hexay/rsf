//! `BaseNetworkable` static groups and connection checks (BaseNetworkable.cs:362-366, 376, 404,
//! 522-540, 1680-1815). Breadth pass: unwired; `close_connections` is the live position form.

use bevy_ecs::prelude::*;

use super::close_connections::near_in;
use super::groups::{Groups, SubscriberIndex};
use super::player::Player;
use super::visibility::{GLOBAL_GROUP, LIMBO_GROUP, MAIN_ISLAND_GROUP, NetworkRange, VisibilityGrid};
use crate::math::Vec3;

/// `server.UsePlayerUpdateJobs`.
pub const USE_PLAYER_UPDATE_JOBS: i32 = 3;

/// port: BaseNetworkable.get_UseParallelSaves — `UsePlayerUpdateJobs >= 4`.
#[crate::probe::hit]
pub fn use_parallel_saves() -> bool {
    USE_PLAYER_UPDATE_JOBS >= 4
}

/// port: BaseNetworkable.GetNetworkTime(ThreadSafeTime&) — the snapshot's `Time`.
#[crate::probe::hit]
pub fn get_network_time_at(thread_safe_time: f32) -> f32 {
    thread_safe_time
}

/// port: BaseNetworkable.get_GlobalNetworkGroup
#[crate::probe::hit]
pub fn global_network_group() -> u32 {
    GLOBAL_GROUP
}

/// port: BaseNetworkable.get_LimboNetworkGroup
#[crate::probe::hit]
pub fn limbo_network_group() -> u32 {
    LIMBO_GROUP
}

/// port: BaseNetworkable.get_MainIslandGroup
#[crate::probe::hit]
pub fn main_island_group() -> u32 {
    MAIN_ISLAND_GROUP
}

/// port: BaseNetworkable.GetGlobalNetworkGroup — by `GlobalNetworkBehavior` name.
#[crate::probe::hit]
pub fn get_global_network_group(behavior: &str) -> u32 {
    super::visibility::global_network_group(behavior)
}

/// `IsDestroyed`'s setter: ours' marker for a killed entity still in the world.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct DestroyedMark;

/// port: BaseNetworkable.set_IsDestroyed — TODO(exact): `networkable_port::is_destroyed` ignores the mark.
#[crate::probe::hit]
pub fn set_is_destroyed(world: &mut World, e: Entity, on: bool) {
    let Ok(mut em) = world.get_entity_mut(e) else { return };
    if on {
        em.insert(DestroyedMark);
    } else {
        em.remove::<DestroyedMark>();
    }
}

/// port: BaseNetworkable.HasCloseConnections(Group,Vector3,Single) — a subscribed player of `group`
/// within `distance` (bounds).
#[crate::probe::hit]
pub fn has_close_connections_in(world: &World, group: u32, pos: Vec3, distance: f32) -> bool {
    near_in(world, group, pos, distance).next().is_some()
}

/// port: BaseNetworkable.GetCloseConnections(Group,Vector3,Single,List) — appended to `players`,
/// each once.
#[crate::probe::hit]
pub fn get_close_connections_in(world: &World, group: u32, pos: Vec3, distance: f32, players: &mut Vec<Entity>) {
    for e in near_in(world, group, pos, distance) {
        if !players.contains(&e) {
            players.push(e);
        }
    }
}

/// port: BaseNetworkable.HasConnections(Group,Vector3) — any subscriber with a player.
#[crate::probe::hit]
pub fn has_connections_in(world: &World, group: u32) -> bool {
    let index = &world.resource::<SubscriberIndex>().0;
    world.resource::<Groups>().subscribers(group).iter().any(|c| index.get(c).is_some_and(|&e| world.get::<Player>(e).is_some()))
}

/// port: BaseNetworkable.HasConnections(Vector3) — `pos`'s Small-range group.
#[crate::probe::hit]
pub fn has_connections(world: &World, pos: Vec3) -> bool {
    let terrain = world.resource::<crate::world::WorldInfo>().height.height(pos.x, pos.z);
    let group = world.resource::<VisibilityGrid>().group_id(pos, terrain, NetworkRange::Small);
    has_connections_in(world, group)
}
