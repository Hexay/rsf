//! MoveItem from the player into the open loot container (`PlayerInventory.MoveItem` with a
//! `loot.FindContainer` target).

use bevy_ecs::prelude::*;

use super::deposit_place::{leave_with_player, place, put_back, remove_if_spent, source_after, split_at_limit, split_part, split_refused};
use super::panel::{Looting, clear, mark_dirty};
use super::player_loot::LootRef;
use super::source;
use crate::deployable::ctx;
use crate::deployable::display::shopfront_items;
use crate::deployable::farm::workbench_upgrades;
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::nested_loot::{box_mods_changed, entered_box};
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;
use crate::truth::ItemDefinitions;

/// `PlayerInventoryErrors.DoesntAcceptPlayerItems`.
pub(super) const DOESNT_ACCEPT_PLAYER_ITEMS: (&str, &str) = ("error_doesntacceptplayeritems", "Container does not accept player items!");

/// port: PlayerLoot.FindContainer — the open loot source if `container` is its container or one
/// nested in its items (a backpack's, a weapon's contents).
#[crate::probe::hit]
pub fn looted_container(world: &World, player: Entity, container: u64) -> Option<Entity> {
    let l = world.get::<Looting>(player)?;
    if let Some(opened) = super::player_loot::opened_contents(world, player) {
        let src = l.source?;
        return source::get(world, player, src).and_then(|c| super::nested::container(super::nested::container(c, opened)?, container)).map(|_| src);
    }
    let holds = |e: Entity| {
        let sides = [source::get(world, player, e), shopfront_items::other_side(world, e, player)];
        sides.into_iter().flatten().any(|c| super::nested::container(c, container).is_some())
    };
    let looted = l.containers.iter().filter_map(|c| if let LootRef::Inventory(e) = *c { Some(e) } else { None });
    l.source.into_iter().chain(looted).find(|&e| holds(e))
}

/// `Mathf.Clamp(num2, 1, itemContainer.maxStackSize)` of the opened `container` in `src`.
pub fn clamped(world: &World, player: Entity, src: Entity, container: u64, amount: i32) -> i32 {
    source::get(world, player, src).and_then(|c| super::nested::container(c, container)).map_or(amount, |c| c.limit(amount))
}

/// More than 3 m from the looted entity (`src`: the one that holds the container, a lift's car's module storage).
fn out_of_reach(world: &World, player: Entity, src: Entity) -> bool {
    let source = world.get::<Looting>(player).and_then(|l| l.source).filter(|&s| crate::deployable::car_lift::loot::is_lift(world, s));
    distance(world, source.unwrap_or(src), eyes_position(world, player)) > 3.0
}

/// The open loot panel's source, if it has a container.
pub fn open_loot(world: &World, player: Entity) -> Option<Entity> {
    let src = world.get::<Looting>(player)?.source?;
    source::get(world, player, src).is_some().then_some(src)
}

/// port: Item.MoveToContainer into the looted container or one nested in it (`container`; 0: the
/// looted container itself) — `amount` of the player's item `uid` (split off when partial) onto a
/// stack of the same item with room, else into `slot` (or the first free one); a different item
/// in `slot` swaps (`swap::to_loot`). An item the container refuses stays with the player.
/// TODO(exact): the ItemFilter overrides [`item_filter`] lacks.
#[crate::probe::hit]
pub fn move_to_loot(world: &mut World, player: Entity, src: Entity, container: u64, uid: u64, slot: i32, amount: i32) {
    crate::vehicle::horse_inventory::loot::refresh_filter(world, src);
    let named = container != 0;
    let root = source::get(world, player, src).map(|c| c.uid);
    let container = if named { container } else { super::player_loot::opened_contents(world, player).unwrap_or(0) };
    let container = if container == 0 { root.unwrap_or(0) } else { container };
    if Some(container) == root && crate::base::storage::deposit(world, player, src, uid, slot, amount) {
        return;
    }
    if world.get_entity(src).is_err() || out_of_reach(world, player, src) {
        clear(world, player);
        return;
    }
    let Some(item) = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| super::nested::item(&inv.containers, uid))
        .cloned()
    else {
        tracing::debug!(target: "rsf_server::validate", "MoveItem to loot: no item {uid}");
        return;
    };
    if let Some(locked) = shopfront_items::refused_by_other_side(world, src, player, container) {
        if !locked {
            split_refused(world, player, src, &item, amount);
        }
        return;
    }
    let Some(mut loot) = source::get(world, player, src).cloned() else {
        return;
    };
    let closed = super::nested::closed_backpack(&loot, world.resource::<ItemDefinitions>(), container);
    let Some(target) = super::nested::container_mut(&mut loot, container) else {
        return;
    };
    if target.is_locked() {
        tracing::debug!(target: "rsf_server::validate", "MoveItem to loot: locked");
        // without a named container vanilla only skips the locked ones
        if named {
            crate::building::errors::show_toast(world, player, crate::base::storage::CONTAINER_LOCKED, &[]);
        }
        return;
    }
    if target.input_blocked() {
        tracing::debug!(target: "rsf_server::validate", "MoveItem to loot: no player items");
        if named {
            crate::building::errors::show_toast(world, player, DOESNT_ACCEPT_PLAYER_ITEMS, &[]);
        }
        return;
    }
    let amount = if named { target.limit(amount) } else { amount };
    let mut slot = slot;
    if slot == -1 && Some(container) == root {
        slot = ideal_slot(world, player, src, target, &item).unwrap_or(-1);
        if slot == i32::MIN {
            tracing::debug!(target: "rsf_server::validate", "MoveItem to loot: no ideal slot for item {}", item.itemid);
            split_refused(world, player, src, &item, amount);
            return;
        }
        if let (-1, crate::item::container::Accept::Workbench { .. }) = (slot, target.accept) {
            slot = workbench_upgrades::first_free_slot(target, world.resource::<ItemDefinitions>(), &item).unwrap_or(-1);
        }
    }
    if slot == -1 {
        slot = super::nested::conflict_slot(target, world.resource::<ItemDefinitions>(), &item).unwrap_or(-1);
    }
    let occupant = (slot >= 0).then(|| target.slot(slot).map(|i| target.items[i].clone())).flatten();
    let defs = world.resource::<ItemDefinitions>();
    if let Some(o) = occupant.filter(|o| o.uid != item.uid && !o.can_stack(defs, target.max_stackable(o), &item))
        && let Err(reason) = crate::entity::player_inv_events::can_swap_items_from(world, player, src, &o, &item)
    {
        crate::building::errors::show_toast_overlay(world, player, reason, true, &[]);
        return;
    }
    if Some(container) == root && !shopfront_items::can_accept(world, src, player, uid, amount < item.amount) {
        tracing::debug!(target: "rsf_server::validate", "MoveItem to loot: no trader's own item {uid}");
        split_refused(world, player, src, &item, amount);
        return;
    }
    if closed
        || !target.can_accept_item(world.resource::<ItemDefinitions>(), &item, slot)
        || (Some(container) == root && !(crate::deployable::display::vending_guard::can_accept_item(world, src, player) && item_filter(world, src, &item, slot)))
        || (Some(container) == root && workbench_upgrades::blocked_by_clearance(world, src, item.itemid))
        || !crate::plugins::item_hooks::can_accept_item(world, target.uid, &item, slot, Some(player))
    {
        tracing::debug!(target: "rsf_server::validate", "MoveItem to loot: refused item {}", item.itemid);
        split_refused(world, player, src, &item, amount);
        return;
    }
    if super::swap::to_loot(world, player, src, container, uid, slot, amount) {
        push_out_conflicting(world, player, src, container, uid);
        return;
    }
    let (mut part, kept) = split_part(world, player, &item, amount);
    let mut gate = crate::plugins::item_hooks::settle_accept(world, Some(player), |w, gate| {
        place(w.resource::<ItemDefinitions>(), &mut target.clone(), &mut part.clone(), slot, gate);
    });
    if place(world.resource::<ItemDefinitions>(), target, &mut part, slot, &mut gate) == 0 {
        tracing::debug!(target: "rsf_server::validate", "MoveItem to loot: no room for item {}", part.itemid);
        if let Some(kept) = kept {
            put_back(world, player, src, kept, &part);
        }
        return;
    }
    let spent = kept.is_some() || part.amount <= 0;
    let at_limit = if kept.is_none() { split_at_limit(world, player, target, &item, &part) } else { None };
    let (kept, uid_in) = at_limit.unwrap_or_else(|| (source_after(kept, part.clone()), part.uid));
    leave_with_player(world, player, uid, kept.amount, kept.ownership);
    source::set(world, player, src, loot);
    entered_box(world, Some(player), src, uid_in);
    remove_if_spent(world, player, src, &part, spent);
    mark_dirty(world, player);
    if Some(container) == root {
        crate::farming::fertilizer::on_item_added(world, src, part.itemid);
        crate::deployable::signs::decor::on_fish_added_or_removed(world, src);
        crate::deployable::on_inventory_dirty(world, src);
        crate::deployable::mailbox::on_item_added_or_removed(world, src, true);
        crate::deployable::small::beehive::on_item_added_or_removed(world, src);
        workbench_upgrades::on_item_added_or_removed(world, src, part.itemid, slot, true);
        super::container_io::on_fuse_added_or_removed(world, src);
        shopfront_items::changed(world, src);
    }
    push_out_conflicting(world, player, src, container, uid_in);
}

/// Item.RemoveConflictingSlots of the player's `uid`, now in `src`'s `container` (a gun in a box).
fn push_out_conflicting(world: &mut World, player: Entity, src: Entity, container: u64, uid: u64) {
    let out = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut l = source::get_mut(world, player, src)?;
        let holds = super::nested::container(&l, container)?;
        if holds.available_slots.is_empty() {
            return None;
        }
        Some(super::nested::take_conflicting(super::nested::container_mut(&mut l, container)?, &defs, uid))
    });
    super::nested::give_conflicting(world, player, out.unwrap_or_default());
    box_mods_changed(world, player, src, container);
}

/// The entity's ItemFilter for its own inventory. A locker's `slot` -1: a stack there has room, and its slot passed when it came.
fn item_filter(world: &World, src: Entity, item: &Item, slot: i32) -> bool {
    if crate::base::locker::is_locker(world, src) {
        return slot == -1 || crate::base::locker::item_filter(world, item, slot);
    }
    if ctx::is(world, src, "Recycler") {
        return crate::io::recycler::item_filter(world, src, item, slot);
    }
    if ctx::is(world, src, crate::deployable::electric::torch_holder::CLASS) {
        return crate::deployable::electric::torch_holder::item_filter(world, src, item.itemid);
    }
    if let Some(allowed) = crate::deployable::mailbox::item_filter(world, src, item.itemid) {
        return allowed;
    }
    if let Some(allowed) = crate::deployable::media::cassette_player::item_filter(world, src, item.itemid) {
        return allowed;
    }
    !ctx::is(world, src, "EngineStorage") || crate::vehicle::engine::storage::item_filter(world, src, item, slot)
}

/// Item.MoveToContainer's `IIdealSlotEntity.GetIdealSlot` step for a move into the entity's own inventory, taken
/// only when no stack of the item has room; a research table's scrap goes to slot 1 unless that is full.
/// `i32::MIN`: the move fails. TODO(exact): what a stack leaves over asks again (Item.MoveToContainer's retry).
fn ideal_slot(world: &World, player: Entity, src: Entity, target: &crate::item::ItemContainer, item: &Item) -> Option<i32> {
    if let crate::item::container::Accept::Research { scrap } = target.accept {
        let room = target.slot(1).is_none_or(|i| target.items[i].amount < target.max_stackable(item));
        return (item.itemid == scrap && room).then_some(1);
    }
    let defs = world.resource::<ItemDefinitions>();
    if target.items.iter().any(|s| s.amount < target.max_stackable(s) && s.can_stack(defs, target.max_stackable(s), item)) {
        return None;
    }
    if crate::autoturret::brain(world, src).is_some() {
        return Some(crate::autoturret::weapon::ideal_slot(defs, target, item)).filter(|&s| s >= 0);
    }
    if ["RepairBench", "HuntingTrophy"].iter().any(|t| ctx::is(world, src, t)) {
        return Some(0);
    }
    if crate::base::locker::is_locker(world, src) {
        return Some(crate::base::locker::ideal_slot(world, target, item));
    }
    if ctx::is(world, src, "EngineStorage") {
        return Some(crate::vehicle::engine::storage::ideal_slot(world, src, target, item));
    }
    let cupboard = ctx::prefab(world, src).filter(|p| p.is("BuildingPrivlidge"))?;
    cupboard.fields.base.allowed_construction_items.iter().any(|n| defs.by_name(n).is_some_and(|d| d.itemid == item.itemid)).then_some(())?;
    if crate::entity::player_flags::is_in_tutorial(world, player) {
        return Some(0);
    }
    (24..=27).find(|&s| target.slot(s).is_none())
}
