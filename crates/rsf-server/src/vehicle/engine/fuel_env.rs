//! The fuel tank side of the engine `Env` (`env.rs`): slot 0's item and its use.

use bevy_ecs::prelude::*;

use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// Slot 0's amount and its max stack in tank `t`.
pub(super) fn fuel_item(world: &World, t: Entity) -> Option<(i32, i32)> {
    let c = &world.get::<LootInventory>(t)?.0;
    let item = &c.items[c.slot(0)?];
    // Item.MaxStackable: the container's maxStackSize caps it (a DPV's tank: 100)
    let def = world.resource::<ItemDefinitions>().get(item.itemid).map_or(1, |d| d.stackable);
    let stack = if c.max_stack_size > 0 { c.max_stack_size.min(def) } else { def };
    Some((item.amount, stack))
}

/// `UseItem(amount)` on tank `t`'s slot 0 of vehicle `e`; true when it was used up.
pub fn use_item(world: &mut World, e: Entity, t: Entity, amount: i32) -> bool {
    let Some(uid) = world.get::<LootInventory>(t).and_then(|c| c.0.slot(0).map(|i| c.0.items[i].uid)) else { return false };
    super::torpedo::use_storage_item_amount(world, t, uid, amount);
    let used_up = world.get::<LootInventory>(t).is_some_and(|c| c.0.find(uid).is_none());
    if used_up {
        crate::item::removes::queue_fuel(world, e, uid);
    }
    used_up
}
