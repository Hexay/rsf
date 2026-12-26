//! A mixing table's slots: reading them in order, items in and out, and a `MoveItem` that changes them.

use bevy_ecs::prelude::*;

use super::mixing::{edit, is_table, state, stop_mixing};
use crate::deployable::ctx;
use crate::deployable::racks::env::WorldEnv;
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;
use crate::item::moves::{BELT, MAIN};
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::truth::ItemDefinitions;
use crate::truth::recipes::Recipe;

/// `item.MoveToContainer(inventory, slot)` onto a stack or into a free slot; what did not fit.
pub(super) fn store(world: &mut World, e: Entity, item: Item, slot: i32) -> Option<Item> {
    let amount = item.amount;
    let placed = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<LootInventory>(e)?;
        let n = crate::loot::deposit::place(&defs, &mut inv.0, item.clone(), slot, &mut crate::item::gate::Gate::open());
        inv.0.dirty |= n > 0;
        Some(n)
    });
    super::bench::loot_dirty(world, e);
    let left = amount - placed.unwrap_or(0);
    (left > 0).then_some(Item { amount: left, ..item })
}

/// port: MixingTable.ReturnExcessItems
#[crate::probe::hit]
pub(super) fn return_excess(world: &mut World, e: Entity, recipe: &Recipe, quantity: i32, player: Entity) {
    for (slot, &(_, count)) in (0..).zip(&recipe.ingredients) {
        let excess = |inv: &LootInventory| inv.0.slot(slot).map(|i| (i, inv.0.items[i].amount - count * quantity));
        let Some((i, excess)) = world.get::<LootInventory>(e).and_then(excess) else { break };
        if excess <= 0 {
            continue;
        }
        let uid = world.resource_mut::<crate::entity::NetIds>().take().0;
        let part = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            // Item.SplitItem marks nothing dirty: the smaller amount goes out with the table's next change.
            let mut inv = world.get_mut::<LootInventory>(e)?;
            crate::item::give::split_item(&defs, &mut inv.0.items[i], excess, uid, None)
        });
        if let Some(part) = part
            && let Err(part) = to_player(world, part, player)
        {
            WorldEnv::new(world).drop_from(e, part);
        }
    }
}

/// `MoveToContainer(containerMain) || MoveToContainer(containerBelt)`.
pub(super) fn to_player(world: &mut World, item: Item, player: Entity) -> Result<(), Item> {
    if world.get::<PlayerInventory>(player).is_none() {
        return Err(item);
    }
    let mut env = WorldEnv::new(world);
    env.give(item, player, MAIN, -1).or_else(|item| env.give(item, player, BELT, -1))
}

/// port: MixingTable.GetItemWaterAmount — the liquid in a one-slot bottle: (itemid, amount).
#[crate::probe::hit]
pub fn water(item: &Item) -> Option<(i32, i32)> {
    const LIQUID: i32 = 2;
    let c = item.contents.as_ref().filter(|c| c.capacity == 1 && c.allowed_contents == LIQUID)?;
    c.items.first().filter(|i| i.amount > 0).map(|i| (i.itemid, i.amount))
}

/// port: MixingTable.GetOrderedContainerItems — `(itemid, amount)` up to the first gap; `false`: more after it.
#[crate::probe::hit]
pub(super) fn ordered_items(world: &World, e: Entity) -> (Vec<(i32, i32)>, bool) {
    let Some(LootInventory(inv)) = world.get::<LootInventory>(e) else { return (Vec::new(), true) };
    let slots: Vec<Option<usize>> = (0..inv.capacity).map(|s| inv.slot(s)).collect();
    let filled = slots.iter().take_while(|s| s.is_some()).count();
    let items = slots.iter().take(filled).flatten().map(|&i| water(&inv.items[i]).unwrap_or((inv.items[i].itemid, inv.items[i].amount)));
    (items.collect(), slots.iter().skip(filled).all(Option::is_none))
}

/// The table `player` has open, and its items (uid, itemid, amount, slot).
pub struct Watch(Entity, Vec<(u64, i32, i32, i32)>);

fn contents(world: &World, e: Entity) -> Vec<(u64, i32, i32, i32)> {
    world.get::<LootInventory>(e).map_or_else(Vec::new, |i| i.0.items.iter().map(|i| (i.uid, i.itemid, i.amount, i.position)).collect())
}

/// Before a `MoveItem`: see `moved`.
pub fn watch(world: &World, player: Entity) -> Option<Watch> {
    let e = world.get::<Looting>(player)?.source.filter(|&e| is_table(world, e))?;
    Some(Watch(e, contents(world, e)))
}

/// port: MixingTable.OnInventoryDirty — after a `MoveItem` that changed the table: a mix stops, and
/// what left goes through `removed`. TODO(exact): anything else that changes the table (industrial
/// adaptor, drop, plugin, spoiling) doesn't stop a mix.
#[crate::probe::hit]
pub fn moved(world: &mut World, before: Option<Watch>) {
    let Some(Watch(e, before)) = before else { return };
    let after = contents(world, e);
    for gone in before.iter().filter(|b| !after.iter().any(|a| a.0 == b.0)) {
        removed(world, e, gone.1);
    }
    if after != before {
        stop_mixing(world, e);
    }
}

/// port: MixingTable.OnItemAddedOrRemoved — `added` false: taking out the product clears `pendingItemId`.
#[crate::probe::hit]
pub(super) fn removed(world: &mut World, e: Entity, itemid: i32) {
    if state(world, e).times.pending_item_id == itemid {
        edit(world, e, |m| m.times.pending_item_id = 0);
        ctx::update_now(world, e);
    }
}
