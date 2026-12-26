//! Where `unload_ammo` puts a FlameThrower's or Chainsaw's fuel.

use bevy_ecs::prelude::*;

use crate::entity::inventory::PlayerInventory;
use crate::item::moves::{MAIN, MoveOpts, Moving};
use crate::truth::ItemDefinitions;

/// `n` of `fuel_type` into the player's main container, or dropped from the eyes when it doesn't fit.
pub(super) fn give(world: &mut World, player: Entity, fuel_type: &str, n: i32) {
    let Some(itemid) = world.resource::<ItemDefinitions>().by_name(fuel_type).map(|d| d.itemid) else { return };
    let Some(item) = crate::gather::give::create(world, itemid, n) else { return };
    let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        inv.containers.move_to_container(&defs, Moving::Loose(item), MAIN, -1, MoveOpts::default()).err()
    });
    if let Some(item) = rest {
        let at = crate::entity::bounds::eyes_position(world, player).into();
        let v = crate::item_physics::velocity::player_drop(world, player);
        crate::entity::world_item::drop_moving(world, item, at, v);
    }
}
