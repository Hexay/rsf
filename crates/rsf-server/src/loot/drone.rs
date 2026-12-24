//! `Drone.SV_OpenStorage`: the drone's child `DroneStorage` through `StorageContainer.PlayerOpenLoot`.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::is;

pub const SV_OPEN_STORAGE: u32 = 795_740_894;

/// The RPC with its guard (`IsVisible(3)`); `false`: `target` is no drone.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity) -> bool {
    if !is(world, target, "Drone") {
        return false;
    }
    if crate::rpc_surface::guards::test(world, player, target, SV_OPEN_STORAGE, crate::rpc_surface::Guard::IsVisible(3.0)) {
        sv_open_storage(world, player, target);
    }
    true
}

/// port: Drone.SV_OpenStorage — `storageDrop` (its `DroneStorage` child) `PlayerOpenLoot`.
/// TODO(exact): `DroneStorage.CanOpenLootPanel`'s 0.14 m upward SweepTest of the drone's body ("Drone is stuck").
#[crate::probe::port(this = drone)]
pub fn sv_open_storage(world: &mut World, player: Entity, drone: Entity) {
    if !can_be_looted(world, drone, player) {
        tracing::debug!(target: "rsf_server::validate", "SV_OpenStorage: CanBeLooted");
        return;
    }
    let kids = crate::children::parented_children(world, drone);
    if let Some(s) = kids.into_iter().find(|&c| is(world, c, "DroneStorage")) {
        super::panel::player_open_loot(world, player, s);
    }
}

/// port: Drone.CanBeLooted — not with its bounds in a safe zone.
#[crate::probe::port(this = drone)]
pub fn can_be_looted(world: &World, drone: Entity, player: Entity) -> bool {
    let bounds = crate::entity::bounds::world_bounds(world, drone);
    !bounds.is_some_and(|b| crate::world::safe_zones::is_bounds_inside(world, &b)) && crate::entity::state_port::can_be_looted(world, drone, player)
}
