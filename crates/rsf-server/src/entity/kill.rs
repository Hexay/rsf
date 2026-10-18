//! Removing a networkable from the world.

use bevy_ecs::prelude::*;
use rsf_net::{DestroyMode, EntityDestroy};

use super::groups::Groups;
use super::{NetIndex, Networkable};
use crate::net::{SendInfo, encode};

/// port: BaseNetworkable.Kill(DestroyMode.None)
pub fn kill(world: &mut World, e: Entity) {
    kill_mode(world, e, DestroyMode::NONE);
}

/// port: BaseNetworkable.Kill — children first (a player's held entities), then
/// `TerminateOnClient(mode)` (EntityDestroy to the group's subscribers), leave the group,
/// despawn. Queued snapshots of it are skipped when flushed.
pub fn kill_mode(world: &mut World, e: Entity, mode: DestroyMode) {
    let Some(net) = world.get::<Networkable>(e).cloned() else {
        return;
    };
    for child in super::held::children_of(world, net.id) {
        kill(world, child);
    }
    if let Some(g) = net.group {
        let subs = world.resource::<Groups>().subscribers(g).to_vec();
        if !subs.is_empty()
            && let Some(data) = encode(&EntityDestroy { id: net.id.0, mode })
        {
            world
                .resource_mut::<crate::net::Outbox>()
                .broadcast(subs, &data, SendInfo::RELIABLE);
        }
        world.resource_mut::<Groups>().leave(g, net.id);
    }
    world.resource_mut::<NetIndex>().0.remove(&net.id);
    super::colliders::remove_colliders(world, e);
    if let Some(s) = world.get::<super::spawn::Spawnable>(e).copied() {
        world
            .get_resource_or_init::<super::spawn::Despawned>()
            .0
            .push(s);
    }
    world.despawn(e);
}
