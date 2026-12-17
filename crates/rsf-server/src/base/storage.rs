//! The storage side base life adds to the M4 loot panel: `StorageContainer.PlayerOpenLoot`'s
//! gates (locked, in use, `CanOpenLootPanel` with the lock), and ovens' own item rules for
//! deposits and withdrawals (`BaseOven.ItemFilter`, `OnItemAddedOrRemoved`).

use bevy_ecs::prelude::*;

use crate::entity::flags_port::{is_locked, is_open, is_transferring};
use super::{cook, oven};
use crate::entity::NetIds;
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;
use crate::truth::{ItemDefinitions, Prefabs};

type Phrase = (&'static str, &'static str);
pub(crate) const LOCKED_MESSAGE: Phrase = ("storage.locked", "Can't loot right now");
const IN_USE: Phrase = ("storage.in_use", "Already in use");
pub(crate) const CONTAINER_LOCKED: Phrase = ("error_containerlocked", "Container locked");

/// port: StorageContainer.PlayerOpenLoot's checks before `StartLootingEntity` — `IsLocked`
/// (Red_Normal "storage.locked"), `onlyOneUser` while open (Red_Normal "storage.in_use"),
/// `CanOpenLootPanel`: `needsBuildingPrivilegeToUse` needs `CanBuild`, a lock's `OnTryToOpen`
/// (Error "Container locked"). No transfers or vehicle parents.
#[crate::probe::hit]
pub fn can_open(world: &mut World, player: Entity, e: Entity) -> bool {
    if is_locked(world, e) || is_transferring(world, e) {
        super::toast(world, player, 1, LOCKED_MESSAGE);
        return false;
    }
    let Some(base) = world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map(|p| p.fields.base.clone())
    else {
        return true;
    };
    if base.only_one_user && is_open(world, e) {
        super::toast(world, player, 1, IN_USE);
        return false;
    }
    if !crate::vehicle::loot::modules_allow_loot(world, e, player) {
        return false;
    }
    if base.needs_building_privilege_to_use && !crate::privilege::lookup::can_build(world, player) {
        return false;
    }
    if !super::lock::entity_can_open(world, e, player) {
        super::toast(world, player, 5, CONTAINER_LOCKED);
        return false;
    }
    true
}

/// MoveItem of `amount` of the player's item `uid` into an oven being looted (`slot` -1: the
/// oven picks); `false` when `src` is no oven (the generic deposit runs).
pub fn deposit(world: &mut World, player: Entity, src: Entity, uid: u64, slot: i32, amount: i32) -> bool {
    if oven::fields(world, src).is_none() {
        return false;
    }
    if distance(world, src, eyes_position(world, player)) > 3.0 {
        crate::loot::panel::clear(world, player);
        return true;
    }
    let Some(item) = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| inv.containers.item(uid))
        .cloned()
    else {
        return true;
    };
    let mut part = item.clone();
    part.amount = amount.min(item.amount);
    if !crate::plugins::item_hooks::accepts_into(world, src, &part, slot, Some(player)) {
        return true;
    }
    let answer = crate::plugins::stack_hooks::item_split(world, player, &item, part.amount);
    if part.amount < item.amount {
        part = split(world, &item, part.amount, answer.as_ref());
    }
    let (moved, take) = (part.amount, part.amount);
    let pid = crate::deployable::ctx::net_id(world, player);
    let rest = match cook::move_into(world, src, part, slot, Some(pid)) {
        Ok(()) => 0,
        Err(i) => i.amount,
    };
    let placed = moved - rest;
    if placed > 0 {
        let after = crate::item::give::SplitAnswer::source_after(answer.as_ref(), item.amount, take, rest);
        take_from_player(world, player, uid, item.amount - after);
        crate::loot::panel::mark_dirty(world, player);
    }
    true
}

/// `Item.SplitItem`'s new item: `CreateByItemID` (fresh cook time and fuel, no flags), or a
/// plugin's OnItemSplit item.
fn split(world: &mut World, item: &Item, amount: i32, answer: Option<&crate::item::give::SplitAnswer>) -> Item {
    let uid = world.resource_mut::<NetIds>().take().0;
    if let Some(mut part) = answer.and_then(|a| a.part(world.resource::<ItemDefinitions>(), uid)) {
        part.position = item.position;
        return part;
    }
    match world.resource::<ItemDefinitions>().get(item.itemid) {
        Some(d) => {
            let mut i = Item::new(uid, d, amount, item.skin);
            i.position = item.position;
            i
        }
        None => Item {
            uid,
            amount,
            ..item.clone()
        },
    }
}

fn take_from_player(world: &mut World, player: Entity, uid: u64, n: i32) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let Some((c, i)) = inv.containers.find(uid) else {
        return;
    };
    let left = inv.containers.0[c].items[i].amount - n;
    if left <= 0 {
        let _ = inv.containers.0[c].remove(uid);
    } else {
        inv.containers.0[c].items[i].amount = left;
        inv.containers.0[c].dirty = true;
    }
}

/// An item about to leave an oven for the player (`split`: a new item split off): the removed
/// item's OnItemAddedOrRemoved resets its cook time and clears OnFire / Cooking; a split part is
/// a fresh item.
pub fn taken_out(world: &World, src: Entity, item: &mut Item, split: bool) {
    if oven::fields(world, src).is_none() {
        return;
    }
    let Some(info) = super::oven_model::info(world.resource::<ItemDefinitions>(), item.itemid) else {
        return;
    };
    let composter = super::oven_model::kind(world, src) == rsf_deploy::ovens::Kind::Composter;
    if let Some(c) = if composter { info.compostable } else { info.cookable } {
        item.cook_time = c.cook_time;
    }
    item.flags &= !(oven::ITEM_ON_FIRE | oven::ITEM_COOKING);
    if split && let Some(b) = info.burnable {
        item.fuel = b.fuel_amount;
    }
}

/// `LootContainer.HasBeenLooted` (not saved; `SpawnLoot` clears it).
#[derive(Component, Debug, Clone, Copy)]
pub struct HasBeenLooted;

/// After `item` left a looted container: `whole` — OnItemAddedOrRemoved(false) (a mailbox's full
/// flag, an oven's); a part split off — an oven's OnItemRemovedFromStack visual food count.
pub fn after_take(world: &mut World, src: Entity, item: &Item, whole: bool) {
    if whole {
        crate::deployable::mailbox::on_item_added_or_removed(world, src, false);
        crate::deployable::small::beehive::on_item_added_or_removed(world, src);
        if crate::deployable::ctx::is(world, src, "LootContainer") {
            world.entity_mut(src).insert(HasBeenLooted);
        }
    }
    if oven::fields(world, src).is_some() {
        cook::on_taken(world, src, item, whole);
    }
}
