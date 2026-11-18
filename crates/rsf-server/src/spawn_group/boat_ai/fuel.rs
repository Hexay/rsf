use bevy_ecs::prelude::*;

use crate::item::ItemContainer;
use crate::item::gate::Gate;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// The rhib fuel storage's `allowedItem`.
const FUEL: &str = "lowgradefuel";
const MIN_FUEL: i32 = 50;

#[crate::probe::hit]
/// port: BoatAI.EnsureHasFuel → EntityFuelSystem.AddFuel → ItemContainer.AddItem — below 50 in
/// slot 0, the difference goes onto the first fuel stack with room, else into a new item.
pub fn ensure_has_fuel(world: &mut World, boat: Entity) {
    let Some(tank) = crate::vehicle::loot::fuel_storage(world, boat) else { return };
    let Some(itemid) = world.resource::<ItemDefinitions>().by_name(FUEL).map(|d| d.itemid) else { return };
    let Some(LootInventory(mut c)) = world.entity_mut(tank).take::<LootInventory>() else { return };
    let have = c.slot(0).map_or(0, |i| c.items[i].amount.max(0));
    if have < MIN_FUEL {
        let amount = MIN_FUEL - have;
        let find = |c: &ItemContainer, gate: &mut Gate| c.items.iter().position(|i| i.itemid == itemid && i.amount < gate.max_stack(c, i));
        let mut gate = crate::plugins::stack_hooks::settle_max(world, tank, |_, g| _ = find(&c, g));
        if let Some(i) = find(&c, &mut gate) {
            c.items[i].amount += amount;
            c.dirty = true;
        } else if let Some(item) = crate::item_create::create(world, itemid, amount)
            && let Some(rest) = crate::loot::move_to_gated(world, tank, &mut c, item)
        {
            crate::building::pay::remove_item(world, &rest);
        }
    }
    world.entity_mut(tank).insert(LootInventory(c));
}
