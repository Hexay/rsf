//! `PlayerInventory.MoveItem`'s refusals: who may take an item from where.

use bevy_ecs::prelude::*;

use super::inventory::PlayerInventory;
use super::player::Player;
use super::player_inv_events::CanMoveFromResponse;
use super::player_stall::is_restrained_or_surrendering;
use crate::deployable::ctx;
use crate::deployable::display::{shopfront, shopfront_items};
use crate::item::{Item, item_flags};
use crate::item::moves::BELT;
use crate::loot::LootInventory;
use crate::truth::items::def_flags;
use crate::truth::{ItemDefinitions, Prefabs};

/// `DamageType.ElectricShock`.
const ELECTRIC_SHOCK: usize = 20;
/// `BasePlayer.TakingRestraintItemError`.
const TAKING_RESTRAINT_ITEM: (&str, &str) = ("error.takingrestraintitem", "Cannot take the item keeping the player restrained!");
/// `PlayerInventoryErrors.InventoryLockedError`.
const INVENTORY_LOCKED: (&str, &str) = ("error.inventorylocked", "Inventory locked!");
/// `PowergridFuseBox.CannotRemoveFusePhrase`.
const CANNOT_REMOVE_FUSE: (&str, &str) = ("fusebox.cannotremove", "Fuses can only be removed via an item swap");
/// `ItemBasedFlowRestrictor.PullLockedError`.
const PULL_LOCKED: (&str, &str) = ("error.pull_locked", "Item is locked in!");
/// `Workbench.RecycleBinNotEmptyPhrase`.
const RECYCLE_BIN_NOT_EMPTY: (&str, &str) = ("workbench.recyclebin.notempty", "Empty the recycle bin before removing it");
/// `WorldItem.NotYourBackPackError`.
const NOT_YOUR_BACKPACK: (&str, &str) = ("error.notyourbackpack", "Cannot move item: Not your backpack!");

/// MoveItem's `CanMoveItemsFrom` for the item `player` takes out of the open loot; false after its toast.
pub fn may_take(world: &mut World, player: Entity, entity: Entity, item: &Item) -> bool {
    if !crate::deployable::display::vending_guard::can_move_from(world, entity, player) {
        return false;
    }
    let Err(reason) = can_move_items_from(world, player, entity, item) else { return true };
    crate::building::errors::show_toast_overlay(world, player, reason, true, &[]);
    false
}

/// ItemCmd's `CanMoveItemsFrom`: no toast. TODO(exact): a vending machine's still shows its own.
pub(super) fn may_command(world: &mut World, player: Entity, entity: Entity, item: &Item) -> bool {
    crate::deployable::display::vending_guard::can_move_from(world, entity, player) && can_move_items_from(world, player, entity, item).is_ok()
}

/// port: PlayerInventory.CanMoveItemsFrom — the entity's `ICanMoveFrom` (a vending machine's: [`may_take`]).
/// TODO(exact): DroneStorage's sweep, GameModeSoftcore's rule.
#[crate::probe::hit(vector = super::move_guards_vector::can_move_items_from)]
pub(super) fn can_move_items_from(world: &mut World, player: Entity, entity: Entity, item: &Item) -> CanMoveFromResponse {
    if world.get::<Player>(entity).is_some() {
        return player_can_move_from(world, entity, item);
    }
    if ctx::is(world, entity, shopfront::CLASS) && !shopfront_items::can_move_from(world, entity, player, item.uid) {
        return Err(shopfront_items::TRADE_UNSUCCESSFUL);
    }
    let in_root = world.get::<LootInventory>(entity).is_some_and(|c| c.0.find(item.uid).is_some());
    if ctx::is(world, entity, "PowergridFuseBox") && in_root {
        // TODO(exact): Server_OnFuseRemovalAttempt's shock effect at the fuse
        crate::combat::hurt_call::hurt_amount(world, player, 2.0, ELECTRIC_SHOCK, Some(entity), false);
        return Err(CANNOT_REMOVE_FUSE);
    }
    if ctx::is(world, entity, "ItemBasedFlowRestrictor") && !crate::io::fuse::can_move_from(world, entity) {
        return Err(PULL_LOCKED);
    }
    // Workbench.IsUpgradeSlot: every slot from the third on
    let filled = item.contents.as_ref().is_some_and(|c| !c.items.is_empty());
    if ctx::is(world, entity, "Workbench") && in_root && item.position >= 2 && filled {
        return Err(RECYCLE_BIN_NOT_EMPTY);
    }
    let backpack = || world.resource::<ItemDefinitions>().get(item.itemid).is_some_and(|d| d.has_flag(def_flags::BACKPACK));
    if ctx::is(world, entity, "WorldItem") && backpack() {
        return Err(NOT_YOUR_BACKPACK);
    }
    Ok(())
}

/// port: BasePlayer.CanMoveFrom — a restrained player keeps the item that restrains them.
#[crate::probe::hit(vector = super::move_guards_vector::player_can_move_from)]
pub(super) fn player_can_move_from(world: &World, from: Entity, item: &Item) -> CanMoveFromResponse {
    if !is_restrained_or_surrendering(world, from) {
        return Ok(());
    }
    let Some(inv) = world.get::<PlayerInventory>(from) else { return Ok(()) };
    let Some((c, _)) = inv.containers.find(item.uid) else { return Ok(()) };
    if inv.containers.0[c].is_locked() {
        return Err(INVENTORY_LOCKED);
    }
    if c == BELT && item.has_flag(item_flags::IS_ON) && is_restraint(world, item) {
        return Err(TAKING_RESTRAINT_ITEM);
    }
    Ok(())
}

/// `ItemModRestraint`: on the handcuffs only.
fn is_restraint(world: &World, item: &Item) -> bool {
    let prefab = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.held_entity);
    prefab.and_then(|p| world.resource::<Prefabs>().get(p)).is_some_and(|p| p.is("Handcuffs"))
}

/// MoveItem's `item.IsLocked() || item.parent.IsLocked()` for an item in a looted player's top containers.
pub fn locked_in_player(world: &World, from: Entity, uid: u64) -> bool {
    let Some(inv) = world.get::<PlayerInventory>(from) else { return false };
    inv.containers.find(uid).is_some_and(|(c, i)| {
        let c = &inv.containers.0[c];
        c.is_locked() || c.items[i].has_flag(item_flags::IS_LOCKED)
    })
}
