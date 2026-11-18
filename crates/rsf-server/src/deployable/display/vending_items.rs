//! [`WorldEnv`]'s item side: stacks as the port sees them, `MoveToContainer`, the machine's
//! container (each change → `OnInventoryDirty`) and the buyer's inventory.

use bevy_ecs::prelude::*;
use rsf_deploy::vending::{Condition, Stack, on_inventory_dirty};

use super::vending_env::WorldEnv;
use crate::entity::NetIds;
use crate::entity::inventory::PlayerInventory;
use crate::farming::entity_of;
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

pub fn stack_of(defs: &ItemDefinitions, i: &Item) -> Stack {
    let def_max = defs.get(i.itemid).and_then(|d| d.max_condition);
    Stack {
        uid: i.uid,
        itemid: i.itemid,
        amount: i.amount,
        position: i.position,
        skin: i.skin,
        condition: i.condition.map(|(c, m)| Condition { condition: c, max: m, def_max: def_max.unwrap_or(m) }),
        stackable: i.stackable,
        // every item's volume is 0 in items.json, never above `maxCurrencyVolume`
        volume: 0,
        attachments: i.contents.as_deref().filter(|c| c.capacity > 0 && c.flags & SHOW_SLOTS_ON_ICON != 0).map(|c| (c.items.iter().map(|a| a.itemid).collect(), c.capacity)),
        ..Default::default()
    }
}

/// `ItemContainer.Flag.ShowSlotsOnIcon`
const SHOW_SLOTS_ON_ICON: i32 = 0x20;

/// `Item.MoveToContainer(container, -1)`: the highest-position stack with room, the rest again;
/// else the first free slot.
pub fn move_into(c: &mut ItemContainer, defs: &ItemDefinitions, mut item: Item) -> Result<(), Item> {
    loop {
        let max = c.max_stackable(&item);
        let target = c.items.iter().filter(|s| s.itemid == item.itemid && s.can_stack(defs, max, &item) && s.amount < max).map(|s| s.position).max();
        let Some(p) = target else {
            item.position = -1;
            return c.insert(item);
        };
        let Some(s) = c.items.iter_mut().find(|s| s.position == p) else { return Err(item) };
        let n = (max - s.amount).min(item.amount);
        s.amount += n;
        item.amount -= n;
        c.dirty = true;
        if item.amount <= 0 {
            return Ok(());
        }
    }
}

impl WorldEnv<'_> {
    pub(super) fn entity(&self, id: u64) -> Option<Entity> {
        entity_of(self.0, id)
    }

    /// `ItemManager.Create`: the uid, then the held entity and contents (`item_create`).
    pub(super) fn new_item(&mut self, itemid: i32, amount: i32) -> Option<Item> {
        crate::item_create::create(self.0, itemid, amount)
    }

    /// `Item.Remove` of an item that left (or never reached) the machine: `ItemModEntity.OnRemove`
    /// kills its held entity.
    pub(super) fn kill_held(&mut self, held: u64) {
        if held != 0
            && let Some(e) = self.entity(held)
        {
            crate::entity::kill::kill(self.0, e);
        }
    }

    /// `f` on machine `m`'s container, then `OnInventoryDirty`.
    pub(super) fn with_stock<R>(&mut self, m: u64, f: impl FnOnce(&mut ItemContainer, &ItemDefinitions) -> R) -> Option<R> {
        let e = self.entity(m)?;
        let r = self.0.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let mut inv = world.get_mut::<LootInventory>(e)?;
            Some(f(&mut inv.0, &defs))
        })?;
        crate::base::oven_items::touch(self.0, e);
        on_inventory_dirty(self, m);
        Some(r)
    }

    /// The loose item `n` of the buyer's stack `uid` (all of it when `whole`).
    pub(super) fn take_from_player(&mut self, buyer: u64, uid: u64, n: i32, whole: bool) -> Option<Item> {
        let p = self.entity(buyer)?;
        let src = (!whole).then(|| self.0.get::<PlayerInventory>(p).and_then(|i| i.containers.item(uid).cloned())).flatten();
        let answer = src.and_then(|src| crate::plugins::stack_hooks::item_split(self.0, p, &src, n));
        let new_uid = if whole { 0 } else { self.0.resource_mut::<NetIds>().take().0 };
        self.0.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let mut inv = world.get_mut::<PlayerInventory>(p)?;
            if whole {
                let (c, _) = inv.containers.find(uid)?;
                inv.containers.0[c].remove(uid)
            } else {
                inv.containers.split_with(&defs, uid, n, new_uid, answer.as_ref())
            }
        })
    }

    /// `GiveItem` of `item` to player `p`, split into stacks of at most its stack size.
    pub(super) fn give_to_player(&mut self, p: Entity, mut item: Item) {
        let mut parts = Vec::new();
        while item.amount > item.stackable.max(1) {
            let uid = self.0.resource_mut::<NetIds>().take().0;
            parts.push(Item { uid, amount: item.stackable, ..item.clone() });
            item.amount -= item.stackable;
        }
        parts.push(item);
        self.0.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let Some(mut inv) = world.get_mut::<PlayerInventory>(p) else { return };
            for part in parts {
                let _ = inv.containers.give(&defs, part, None);
            }
        });
    }
}
