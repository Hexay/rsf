//! Removing a networkable from the world.

use bevy_ecs::prelude::*;

use super::groups::{Groups, destroy_on};
use super::{NetIndex, Networkable};

/// port: BaseNetworkable.Kill — children first (a player's held entities), then
/// `TerminateOnClient(None)` (EntityDestroy to the group's subscribers), leave the group,
/// despawn. Queued snapshots of it are skipped when flushed.
pub fn kill(world: &mut World, e: Entity) {
    let Some(net) = world.get::<Networkable>(e).cloned() else {
        return;
    };
    for child in super::held::children_of(world, net.id) {
        kill(world, child);
    }
    if let Some(g) = net.group {
        let subs = world.resource::<Groups>().subscribers(g).to_vec();
        if !subs.is_empty() {
            destroy_on(world, &subs, net.id);
        }
        world.resource_mut::<Groups>().leave(g, net.id);
    }
    world.resource_mut::<NetIndex>().0.remove(&net.id);
    world.despawn(e);
}
