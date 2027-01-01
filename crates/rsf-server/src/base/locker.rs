//! `Locker`: three gear sets of 14 slots (8 attire, 6 belt); `RPC_Equip` swaps one set with the
//! player's wear and belt.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;

use super::flags::{self, RESERVED1};
use crate::entity::held_parent::{on_given_to_player, on_left_loot, on_left_player, on_put_in_loot};
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::player::{Player, life};
use crate::entity::player_inv_events::on_clothing_changed;
use crate::entity::{Networkable, world_item};
use crate::item::{Item, ItemContainer};
use crate::item::moves::{BELT, MoveOpts, Moving, WEAR};
use crate::loot::LootInventory;
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

/// `StringPool.Get("RPC_Equip")`.
pub const RPC_EQUIP: u32 = 1_799_659_668;
const MAX_GEAR_SETS: i32 = 3;
const SET_SIZE: i32 = 14;
const ATTIRE_SIZE: i32 = 8;
const BELT_SIZE: i32 = 6;
const EQUIP_SOUND: &str = "assets/prefabs/deployable/locker/sound/equip_zipper.prefab";
const CONTAINER_LOCKED: (&str, &str) = ("error_containerlocked", "Container locked");

pub fn is_locker(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("Locker"))
}

fn attire(world: &World, item: &Item) -> bool {
    world.resource::<ItemDefinitions>().get(item.itemid).is_some_and(|d| d.category == "Attire")
}

fn backpack(world: &World, item: &Item) -> bool {
    use crate::truth::items::def_flags::BACKPACK;
    world.resource::<ItemDefinitions>().get(item.itemid).is_some_and(|d| d.has_flag(BACKPACK))
}

/// port: Locker.ItemFilter — the backpack only in a set's backpack slot; attire anywhere, the rest
/// only in belt rows (`GetRowType`).
#[crate::probe::hit]
pub fn item_filter(world: &World, item: &Item, slot: i32) -> bool {
    if backpack(world, item) != is_backpack_slot(slot) {
        return false;
    }
    attire(world, item) || slot % SET_SIZE >= ATTIRE_SIZE
}

/// port: Locker.IsBackpackSlot
#[crate::probe::hit]
fn is_backpack_slot(slot: i32) -> bool {
    (slot - 7) % SET_SIZE == 0
}

/// port: Locker.GetIdealSlot — the first free slot of the item's kind of row; `i32::MIN`: none, the move fails.
#[crate::probe::hit]
pub fn ideal_slot(world: &World, inv: &ItemContainer, item: &Item) -> i32 {
    let attire = attire(world, item);
    (0..inv.capacity)
        .filter(|slot| attire == (slot % SET_SIZE < ATTIRE_SIZE))
        .find(|&slot| !inv.slot_taken(slot) && !(attire && wearable_conflicts_with_row(world, inv, item, slot)))
        .unwrap_or(i32::MIN)
}

/// port: Locker.DoesWearableConflictWithRow
#[crate::probe::hit]
fn wearable_conflicts_with_row(world: &World, inv: &ItemContainer, item: &Item, slot: i32) -> bool {
    let wearable = |i: &Item| world.resource::<ItemDefinitions>().get(i.itemid).is_some_and(|d| d.wearable);
    let covers = |i: &Item| crate::deployable::racks::env::truth(world).wear.get(&i.itemid).copied().unwrap_or_default();
    if !wearable(item) {
        return false;
    }
    if backpack(world, item) != is_backpack_slot(slot) {
        return true;
    }
    let (first, new) = (slot / SET_SIZE * SET_SIZE, covers(item));
    (first..first + ATTIRE_SIZE).filter_map(|s| inv.slot(s)).map(|i| &inv.items[i]).filter(|i| wearable(i)).any(|worn| {
        let worn = covers(worn);
        worn.over & new.over != 0 || worn.under & new.under != 0
    })
}

/// port: Locker.RPC_Equip — IsVisible(3); a valid set, not already equipping, a live player,
/// `CanBeLooted`, the lock's `OnTryToOpen` (Error toast "Container locked"); a swap that moved anything plays the
/// zipper on `spine3`, sets `IsEquipping` (Reserved1) and clears it 1.5 s later.
#[crate::probe::hit]
pub fn rpc_equip(world: &mut World, player: Entity, locker: Entity, args: &[u8]) -> rsf_net::NetResult<()> {
    if !crate::rpc_surface::guards::test(world, player, locker, RPC_EQUIP, crate::rpc_surface::Guard::IsVisible(3.0)) {
        return Ok(());
    }
    let set = NetReader::new(args).i32()?;
    if !(0..MAX_GEAR_SETS).contains(&set) || flags::has(world, locker, RESERVED1) {
        return Ok(());
    }
    if world.get::<Player>(player).is_none_or(|p| p.lifestate != life::ALIVE) || !super::storage::can_be_looted(world, locker, player) {
        return Ok(());
    }
    if !super::lock::entity_can_open(world, locker, player) {
        super::toast(world, player, 5, CONTAINER_LOCKED);
        return Ok(());
    }
    if swap_with_player(world, player, locker, set * SET_SIZE) {
        let bone = world.resource::<StringPool>().get("spine3");
        let zero = crate::math::Vec3::ZERO.into();
        crate::combat::effects::run_on(world, EQUIP_SOUND, player, bone, zero, zero, 0, 0);
        flags::set(world, locker, RESERVED1, true);
        schedule(world, locker, Invoke::ClearEquipping, 1.5);
    }
    Ok(())
}

/// port: Locker.ClearEquipping
#[crate::probe::hit]
pub fn clear_equipping(world: &mut World, locker: Entity) {
    flags::set(world, locker, RESERVED1, false);
}

/// port: Locker.SwapPlayerInventoryWithContainer (doBelt) — every worn item comes off; per attire
/// slot the locker's item goes on (else drops) and the worn one goes into the locker (else back on,
/// else drops); per belt slot the two trade places (each dropping when refused). `true` when any
/// item moved.
#[crate::probe::hit]
fn swap_with_player(world: &mut World, player: Entity, locker: Entity, start: i32) -> bool {
    let mut moved = false;
    let mut worn: Vec<Option<Item>> = (0..ATTIRE_SIZE).map(|j| take_player(world, player, WEAR, j)).collect();
    for (j, worn_item) in worn.iter_mut().enumerate() {
        let (j, slot) = (j as i32, start + j as i32);
        if let Some(item) = take_locker(world, locker, slot) {
            moved = true;
            let rest = if attire(world, &item) { give_player(world, player, item, WEAR, j) } else { Some(item) };
            drop(world, locker, rest);
        }
        if let Some(item) = worn_item.take() {
            moved = true;
            let rest = put_locker(world, locker, item, slot).and_then(|i| give_player(world, player, i, WEAR, j));
            drop(world, locker, rest);
        }
    }
    for k in 0..BELT_SIZE {
        let slot = start + ATTIRE_SIZE + k;
        let mine = take_player(world, player, BELT, k);
        if let Some(item) = take_locker(world, locker, slot) {
            moved = true;
            let rest = give_player(world, player, item, BELT, k);
            drop(world, locker, rest);
        }
        if let Some(item) = mine {
            moved = true;
            let rest = put_locker(world, locker, item, slot);
            drop(world, locker, rest);
        }
    }
    crate::loot::panel::mark_dirty(world, player);
    moved
}

/// `Item.RemoveFromContainer` of the player's item in `slot` (its held entity leaves with it).
fn take_player(world: &mut World, player: Entity, container: usize, slot: i32) -> Option<Item> {
    let mut inv = world.get_mut::<PlayerInventory>(player)?;
    let c = &mut inv.containers.0[container];
    let uid = c.items[c.slot(slot)?].uid;
    let mut item = c.remove(uid)?;
    on_left_player(world, &mut item);
    if container == WEAR {
        on_clothing_changed(world, player);
    }
    Some(item)
}

/// `item.MoveToContainer(player container, slot)`; the item back when refused.
fn give_player(world: &mut World, player: Entity, item: Item, container: usize, slot: i32) -> Option<Item> {
    let uid = item.uid;
    let into = world.get::<PlayerInventory>(player)?.containers.0[container].uid;
    if !crate::plugins::item_hooks::can_accept_item(world, into, &item, slot, None) {
        return Some(item);
    }
    let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        inv.containers.move_to_container(&defs, Moving::Loose(item), container, slot, MoveOpts::default()).err()
    });
    if rest.is_none() {
        on_given_to_player(world, player, uid);
        if container == WEAR {
            on_clothing_changed(world, player);
        }
    }
    rest
}

fn take_locker(world: &mut World, locker: Entity, slot: i32) -> Option<Item> {
    let mut l = world.get_mut::<LootInventory>(locker)?;
    let uid = l.0.items[l.0.slot(slot)?].uid;
    let item = l.0.remove(uid)?;
    on_left_loot(world, &item);
    Some(item)
}

/// `item.MoveToContainer(locker inventory, slot)` into a free slot; the item back when refused.
fn put_locker(world: &mut World, locker: Entity, mut item: Item, slot: i32) -> Option<Item> {
    let ok = item_filter(world, &item, slot)
        && world.get::<LootInventory>(locker).is_some_and(|l| {
            !l.0.slot_taken(slot) && l.0.can_accept_item(world.resource::<ItemDefinitions>(), &item, slot)
        });
    if !ok || !crate::plugins::item_hooks::accepts_into(world, locker, &item, slot, None) {
        return Some(item);
    }
    item.position = slot;
    let mut l = world.get_mut::<LootInventory>(locker)?;
    let placed = item.clone();
    let refused = l.0.insert(item).err();
    if refused.is_none() {
        on_put_in_loot(world, &placed, Some(locker));
    }
    refused
}

/// `item.Drop(GetDropPosition(), GetDropVelocity())`.
fn drop(world: &mut World, locker: Entity, item: Option<Item>) {
    let Some(item) = item else { return };
    let (pos, vel) = crate::loot::drop_point(world, locker);
    world_item::drop_moving(world, item, pos.into(), vel);
}
