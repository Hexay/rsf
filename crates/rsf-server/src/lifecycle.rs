//! `BaseEntity.ServerInit` of the simulated gameplay types, for entities restored from the save
//! and those the server spawns: resource dispensers, combat health, loot inventories.

use bevy_ecs::prelude::*;

use crate::entity::Networkable;

/// port: BaseEntity.ServerInit (the overrides M2 simulates).
pub fn server_init(world: &mut World, e: Entity) {
    crate::gather::resource::server_init(world, e);
    crate::combat::hurt::server_init(world, e);
    crate::loot::server_init(world, e);
}

/// Every restored entity, in net id order so RNG draws replay.
pub fn init_restored(world: &mut World) {
    let mut es: Vec<(u64, Entity)> = world
        .query::<(Entity, &Networkable)>()
        .iter(world)
        .map(|(e, n)| (n.id.0, e))
        .collect();
    es.sort_unstable();
    for (_, e) in es {
        server_init(world, e);
    }
}
