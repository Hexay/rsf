//! `MoveItem` on a `ShopFront`: a trader puts their own items on their own side and takes only those back; every change ends the accepts.

use bevy_ecs::prelude::*;
use rsf_deploy::vending::shopfront as sf;

use super::shopfront::{CLASS, Traders, with_shop};
use crate::base::storage::CONTAINER_LOCKED;
use crate::building::errors::{show_toast, show_toast_overlay};
use crate::deployable::ctx;
use crate::entity::NetIds;
use crate::entity::inventory::PlayerInventory;
use crate::entity::nested_move::Move;
use crate::item::{Item, ItemContainer, item_flags};
use crate::loot::{CustomerInventory, LootInventory, nested, source};
use crate::truth::ItemDefinitions;

/// `ShopFront.TradeUnsuccessfulError`.
pub const TRADE_UNSUCCESSFUL: (&str, &str) = ("error.tradeunsuccessful", "Trade Unsuccessful!");

/// `Some(true)`: `player` is the customer, `Some(false)`: the vendor.
fn side(world: &World, e: Entity, player: Entity) -> Option<bool> {
    let t = world.get::<Traders>(e)?;
    let id = Some(ctx::net_id(world, player));
    if t.customer == id { Some(true) } else { (t.vendor == id).then_some(false) }
}

pub fn is_customer(world: &World, e: Entity, player: Entity) -> bool {
    side(world, e, player) == Some(true)
}

/// The side [`source::get`] does not give `player`.
pub fn other_side(world: &World, e: Entity, player: Entity) -> Option<&ItemContainer> {
    let customer = &world.get::<CustomerInventory>(e)?.0;
    if is_customer(world, e, player) { world.get::<LootInventory>(e).map(|c| &c.0) } else { Some(customer) }
}

/// port: ShopFront.CanMoveFrom — an item lying directly on the trader's own, unlocked side.
#[crate::probe::hit]
pub fn can_move_from(world: &World, e: Entity, player: Entity, uid: u64) -> bool {
    side(world, e, player).is_some() && source::get(world, player, e).is_some_and(|c| !c.is_locked() && c.find(uid).is_some())
}

/// MoveItem of an item on the other side: refused, silently while it is locked.
pub fn refuses_take(world: &mut World, e: Entity, player: Entity, uid: u64) -> bool {
    let Some(c) = other_side(world, e, player).filter(|c| nested::holds(c, uid)) else { return false };
    let locked = c.find(uid).is_some_and(|i| c.is_locked() || c.items[i].has_flag(item_flags::IS_LOCKED));
    if !locked {
        show_toast_overlay(world, player, TRADE_UNSUCCESSFUL, true, &[]);
    }
    true
}

/// MoveItem into `container` on the other side: refused, with a toast while it is locked.
/// TODO(exact): vanilla lets an item into a backpack lying there (its contents have their own rule).
pub fn refuses_other_side(world: &mut World, e: Entity, player: Entity, container: u64, split: bool) -> bool {
    let Some(c) = other_side(world, e, player).filter(|c| nested::container(c, container).is_some()) else { return false };
    if c.is_locked() {
        show_toast(world, player, CONTAINER_LOCKED, &[]);
    } else if split {
        merge_back(world);
    }
    true
}

/// `SplitItem`'s part goes back to its stack, its uid is spent.
fn merge_back(world: &mut World) {
    world.resource_mut::<NetIds>().take();
}

/// port: ShopFront.CanAcceptVendorItem
/// port: ShopFront.CanAcceptCustomerItem — `player`'s own side takes what lies directly in their
/// inventory; the part of a split has no owner yet and is refused.
/// TODO(exact): a split onto a different item stays split in the player's container.
#[crate::probe::hit]
pub fn can_accept(world: &mut World, e: Entity, player: Entity, uid: u64, split: bool) -> bool {
    if !ctx::is(world, e, CLASS) {
        return true;
    }
    if split {
        merge_back(world);
        return false;
    }
    side(world, e, player).is_some() && world.get::<PlayerInventory>(player).is_some_and(|i| i.containers.find(uid).is_some())
}

/// Item.MoveToContainer's swap on a side: out of its container the item has no owner, so the side
/// refuses it and both go back where they were, last in their lists. `false`: no shop front.
/// TODO(exact): their held entities are re-parented.
pub fn swapped_back(world: &mut World, e: Entity, player: Entity, uids: [u64; 2]) -> bool {
    if !ctx::is(world, e, CLASS) {
        return false;
    }
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        inv.containers.0.iter_mut().for_each(|c| to_the_end(c, uids));
    }
    if let Some(mut c) = source::get_mut(world, player, e) {
        to_the_end(&mut c, uids);
    }
    changed(world, e);
    true
}

fn to_the_end(c: &mut ItemContainer, uids: [u64; 2]) {
    for uid in uids {
        if let Some(i) = c.find(uid) {
            let item = c.items.remove(i);
            c.items.push(item);
            c.dirty = true;
        }
    }
}

/// MoveItem of an item on `player`'s side to a container of the shop: `true` when it ends here
/// (the other side, a split, a swap).
pub fn refuses_inside(world: &mut World, e: Entity, player: Entity, m: &Move, item: &Item) -> bool {
    let split = m.amount < item.amount;
    if refuses_other_side(world, e, player, m.to, split) {
        return true;
    }
    let Some(own) = source::get(world, player, e).filter(|c| c.uid == m.to && ctx::is(world, e, CLASS)) else { return false };
    if split {
        merge_back(world);
        return true;
    }
    let occupant = own.slot(m.slot).map(|i| &own.items[i]).filter(|o| o.uid != item.uid);
    let swap = occupant.filter(|o| !o.can_stack(world.resource::<ItemDefinitions>(), own.max_stackable(o), item)).map(|o| o.uid);
    swap.is_some_and(|o| swapped_back(world, e, player, [item.uid, o]))
}

/// port: ShopFront.OnItemAddedOrRemoved
/// port: ShopFront.OnItemAddedToStack
/// port: ShopFront.OnItemRemovedFromStack
#[crate::probe::hit]
pub fn changed(world: &mut World, e: Entity) {
    if ctx::is(world, e, CLASS) {
        with_shop(world, e, |env, s| sf::reset_trade(env, s));
    }
}
