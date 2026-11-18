//! `Drone.SV_OpenStorage`: the drone's child `DroneStorage` through `StorageContainer.PlayerOpenLoot`.

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::truth::Prefabs;

pub const SV_OPEN_STORAGE: u32 = 795_740_894;

fn is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

/// port: Drone.SV_OpenStorage (guard IsVisible(3)) — `storageDrop` (its `DroneStorage` child)
/// `PlayerOpenLoot`. Not ported: `CanBeLooted`'s safe-zone bounds and `DroneStorage.CanOpenLootPanel`'s
/// upward sweep of the drone's body (both pass in open ground). `false`: `target` is no drone.
#[crate::probe::hit]
pub fn sv_open_storage(world: &mut World, player: Entity, target: Entity) -> bool {
    if !is(world, target, "Drone") {
        return false;
    }
    if !crate::rpc_surface::guards::test(world, player, target, SV_OPEN_STORAGE, crate::rpc_surface::Guard::IsVisible(3.0)) {
        return true;
    }
    let mut kids: Vec<(u64, Entity)> =
        world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    kids.sort_unstable();
    let storage = kids.into_iter().map(|(_, e)| e).find(|&c| {
        is(world, c, "DroneStorage") && crate::entity::bounds::parent_entity(world, c) == Some(target)
    });
    if let Some(s) = storage {
        super::panel::player_open_loot(world, player, s);
    }
    true
}
