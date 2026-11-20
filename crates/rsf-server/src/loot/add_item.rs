//! `ItemContainer.AddItem(ItemDefinition, amount, skin, LimitStack)` (skin 0).

use bevy_ecs::prelude::*;

use crate::item::ItemContainer;

/// `ItemContainer.LimitStack`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitStack {
    None,
    Existing,
    All,
}

/// port: ItemContainer.AddItem — tops up existing stacks of the item first (past their max only
/// under `LimitStack.None`), then creates the rest in stacks of the limit; one that does not fit is
/// removed (its uid taken).
#[crate::probe::port(ent = None, user = None)]
pub fn add_item(world: &mut World, owner: Option<Entity>, c: &mut ItemContainer, itemid: i32, mut amount: i32, limit: LimitStack) {
    for i in 0..c.items.len() {
        if amount == 0 {
            return;
        }
        if c.items[i].itemid != itemid {
            continue;
        }
        let max = c.max_stackable(&c.items[i]);
        if max <= c.items[i].amount && limit != LimitStack::None {
            continue;
        }
        c.dirty = true;
        c.items[i].amount += amount;
        amount = 0;
        if c.items[i].amount > max && limit != LimitStack::None {
            amount = c.items[i].amount - max;
            if amount > 0 {
                c.items[i].amount -= amount;
            }
        }
    }
    if amount == 0 {
        return;
    }
    let Some(stackable) = world.resource::<crate::truth::ItemDefinitions>().get(itemid).map(|d| d.stackable) else { return };
    let container_max = if c.max_stack_size <= 0 { i32::MAX } else { c.max_stack_size };
    let chunk = match limit {
        LimitStack::All if c.allow_items_to_increase_to_max_stack_size => stackable.max(container_max),
        LimitStack::All => stackable.min(container_max),
        _ => i32::MAX,
    };
    if chunk <= 0 {
        return;
    }
    while amount > 0 {
        let n = amount.min(chunk);
        let Some(item) = crate::item_create::create(world, itemid, n) else { return };
        amount -= n;
        super::move_or_remove(world, owner, c, item);
    }
}
