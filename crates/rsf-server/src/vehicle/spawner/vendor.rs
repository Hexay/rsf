//! port: VehicleVendor — the `VehicleSpawner` it sells through, and Reserved1 (busy) while that
//! spawner's pad holds a vehicle. Its conversation is `npc::talking`'s.

use bevy_ecs::prelude::*;

use crate::deployable::ctx;
use crate::entity::broadcast::{MESSAGE_MASK, vis_entities_collide};

/// `VehicleVendor.VehicleSpawnerSearchRadius`.
const SEARCH_RADIUS: f32 = 40.0;

/// `spawnerRef`.
#[derive(Component, Debug, Clone, Copy)]
pub struct SpawnerRef(pub Entity);

/// port: VehicleVendor.GetVehicleSpawner — gotcha: vanilla links in both ServerInits (the
/// vendor's `FindVehicleSpawner`, the spawner's `LinkVehicleVendors`); ours finds it at first
/// use, the same answer for map entities that never move.
#[crate::probe::hit]
pub fn get_vehicle_spawner(world: &mut World, vendor: Entity) -> Option<Entity> {
    if let Some(SpawnerRef(s)) = world.get::<SpawnerRef>(vendor).copied()
        && world.get_entity(s).is_ok()
    {
        return Some(s);
    }
    let s = find_vehicle_spawner(world, vendor)?;
    world.entity_mut(vendor).insert(SpawnerRef(s));
    Some(s)
}

/// port: VehicleVendor.FindVehicleSpawner — the nearest spawner within 40 m that spawns for
/// one of the vendor's result actions (none without actions).
#[crate::probe::port(this = vendor)]
pub fn find_vehicle_spawner(world: &World, vendor: Entity) -> Option<Entity> {
    let actions = crate::npc::talking::provider::result_actions(world, vendor);
    let at = crate::entity::bounds::position(world, vendor)?;
    if actions.is_empty() {
        return None;
    }
    let mut best: Option<(f32, Entity)> = None;
    for s in vis_entities_collide(world, at, SEARCH_RADIUS, MESSAGE_MASK) {
        let Some(p) = crate::entity::bounds::position(world, s) else { continue };
        if !ctx::is(world, s, "VehicleSpawner") || !actions.iter().any(|a| super::spawns_for(world, s, &a.broadcast_message)) {
            continue;
        }
        let d = (at - p).length_squared();
        if best.is_none_or(|(b, _)| d < b) {
            best = Some((d, s));
        }
    }
    best.map(|(_, s)| s)
}

/// port: VehicleVendor.UpdateFlags — Reserved1 = the spawner's pad is occupied.
#[crate::probe::port(this = vendor)]
pub fn update_flags(world: &mut World, vendor: Entity) {
    let busy = get_vehicle_spawner(world, vendor).is_some_and(|s| super::is_pad_occupied(world, s));
    ctx::set(world, vendor, crate::base::flags::RESERVED1, busy);
}

/// port: VehicleVendor.Conversation_IsPadUsable — no spawner: usable.
#[crate::probe::port(this = vendor)]
pub fn conversation_is_pad_usable(world: &mut World, vendor: Entity) -> bool {
    get_vehicle_spawner(world, vendor).is_none_or(|s| super::is_pad_usable(world, s))
}
