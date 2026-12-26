//! MoveItem from the player into the open loot container (`PlayerInventory.MoveItem` with a
//! `loot.FindContainer` target).

use bevy_ecs::prelude::*;

use super::panel::{Looting, clear, mark_dirty};
use super::player_loot::LootRef;
use super::source;
use crate::deployable::ctx;
use crate::deployable::farm::workbench_upgrades;
use crate::entity::NetIds;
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
        return source::get(world, src).and_then(|c| super::nested::container(super::nested::container(c, opened)?, container)).map(|_| src);
    }
    let holds = |e: Entity| source::get(world, e).and_then(|c| super::nested::container(c, container)).is_some();
    let looted = l.containers.iter().filter_map(|c| if let LootRef::Inventory(e) = *c { Some(e) } else { None });
    l.source.into_iter().chain(looted).find(|&e| holds(e))
}

/// More than 3 m from the looted entity (`src`: the one that holds the container, a lift's car's module storage).
fn out_of_reach(world: &World, player: Entity, src: Entity) -> bool {
    let source = world.get::<Looting>(player).and_then(|l| l.source).filter(|&s| crate::deployable::car_lift::loot::is_lift(world, s));
    distance(world, source.unwrap_or(src), eyes_position(world, player)) > 3.0
}

/// The open loot panel's source, if it has a container.
pub fn open_loot(world: &World, player: Entity) -> Option<Entity> {
    let src = world.get::<Looting>(player)?.source?;
    source::get(world, src).is_some().then_some(src)
}

/// port: Item.MoveToContainer into the looted container or one nested in it (`container`; 0: the
/// looted container itself) — `amount` of the player's item `uid` (split off when partial) onto a
/// stack of the same item with room, else into `slot` (or the first free one); a different item
/// in `slot` swaps (`swap::to_loot`). An item the container refuses stays with the player.
/// TODO(exact): the ItemFilter overrides [`item_filter`] lacks.
#[crate::probe::hit]
pub fn move_to_loot(world: &mut World, player: Entity, src: Entity, container: u64, uid: u64, slot: i32, amount: i32) {
    let named = container != 0;
    let root = source::get(world, src).map(|c| c.uid);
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
    let Some(mut loot) = source::get(world, src).cloned() else {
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
    if closed
        || !target.can_accept_item(world.resource::<ItemDefinitions>(), &item, slot)
        || (Some(container) == root && !(crate::deployable::display::vending_guard::can_accept_item(world, src, player) && item_filter(world, src, &item, slot)))
        || (Some(container) == root && workbench_upgrades::blocked_by_clearance(world, src, item.itemid))
        || !crate::plugins::item_hooks::can_accept_item(world, target.uid, &item, slot, Some(player))
    {
        tracing::debug!(target: "rsf_server::validate", "MoveItem to loot: refused item {}", item.itemid);
        return;
    }
    if super::swap::to_loot(world, player, src, container, uid, slot, amount) {
        push_out_conflicting(world, player, src, container, uid);
        return;
    }
    let mut part = item.clone();
    part.amount = amount.min(item.amount);
    let answer = crate::plugins::stack_hooks::item_split(world, player, &item, part.amount);
    if part.amount < item.amount {
        part.uid = world.resource_mut::<NetIds>().take().0;
        part.held_entity = 0;
    }
    if let Some(p) = answer.as_ref().and_then(|a| a.part(world.resource::<ItemDefinitions>(), part.uid)) {
        part = p;
    }
    let mut gate = crate::plugins::item_hooks::settle_accept(world, Some(player), |w, gate| {
        place(w.resource::<ItemDefinitions>(), &mut target.clone(), part.clone(), slot, gate);
    });
    let placed = place(world.resource::<ItemDefinitions>(), target, part.clone(), slot, &mut gate);
    if placed == 0 {
        tracing::debug!(target: "rsf_server::validate", "MoveItem to loot: no room for item {}", part.itemid);
        return;
    }
    let after = split_at_limit(world, player, target, &item, &part, placed).unwrap_or_else(|| {
        crate::item::give::SplitAnswer::source_after(answer.as_ref(), item.amount, part.amount, part.amount - placed)
    });
    take_from_player(world, player, uid, item.amount - after);
    source::set(world, src, loot);
    entered_box(world, src, uid);
    mark_dirty(world, player);
    if Some(container) == root {
        crate::farming::fertilizer::on_item_added(world, src, part.itemid);
        crate::deployable::signs::decor::on_fish_added_or_removed(world, src);
        crate::deployable::mailbox::on_item_added_or_removed(world, src, true);
        crate::deployable::small::beehive::on_item_added_or_removed(world, src);
        workbench_upgrades::on_item_added_or_removed(world, src, part.itemid, slot, true);
        super::container_io::on_fuse_added_or_removed(world, src);
    }
    push_out_conflicting(world, player, src, container, uid);
}

/// Item.RemoveConflictingSlots of the player's `uid`, now in `src`'s `container` (a gun in a box).
fn push_out_conflicting(world: &mut World, player: Entity, src: Entity, container: u64, uid: u64) {
    let out = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut l = source::get_mut(world, src)?;
        let holds = super::nested::container(&l, container)?;
        if holds.available_slots.is_empty() {
            return None;
        }
        Some(super::nested::take_conflicting(super::nested::container_mut(&mut l, container)?, &defs, uid))
    });
    super::nested::give_conflicting(world, player, out.unwrap_or_default());
    box_mods_changed(world, src, container);
}

/// The entity's ItemFilter for its own inventory. A locker's `slot` -1: a stack there has room, and its slot passed when it came.
fn item_filter(world: &World, src: Entity, item: &Item, slot: i32) -> bool {
    if crate::base::locker::is_locker(world, src) {
        return slot == -1 || crate::base::locker::item_filter(world, item, slot);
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

/// How much of `part` goes in: into `slot`, onto a stack of it there; auto-placed (`slot` -1) onto the last
/// stack with room, a remainder trying again (`MoveToContainer`'s `flag` retry), else the first free slot, which takes
/// `maxStackSize` at most: the piece there still has `part`'s uid ([`split_at_limit`] renames it).
/// `gate`: OnMaxStackable's answers.
pub fn place(defs: &ItemDefinitions, loot: &mut crate::item::ItemContainer, mut part: Item, slot: i32, gate: &mut crate::item::gate::Gate) -> i32 {
    let mut placed = 0;
    loop {
        let c: &crate::item::ItemContainer = loot;
        let stack = c
            .items
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                (slot == -1 || s.position == slot) && s.itemid == part.itemid && {
                    let max = gate.max_stack(c, s);
                    s.amount < max && s.can_stack(defs, max, &part)
                }
            })
            .max_by_key(|(_, s)| s.position)
            .map(|(i, _)| i);
        let Some(i) = stack else { break };
        let n = (gate.max_stack(loot, &loot.items[i]) - loot.items[i].amount).min(part.amount);
        loot.items[i].amount += n;
        loot.items[i].keep_shorter_times(defs, &part);
        loot.dirty = true;
        placed += n;
        part.amount -= n;
        if part.amount == 0 || slot != -1 {
            return placed;
        }
    }
    if loot.slot_taken(slot) {
        return placed;
    }
    let n = loot.limit(part.amount);
    part.amount = n;
    // MoveToContainer without a slot: the first free one CanMoveTo accepts
    part.position = match slot {
        -1 => match (0..loot.capacity).find(|&i| loot.slot(i).is_none() && loot.can_accept_item(defs, &part, i)) {
            Some(i) => i,
            None => return placed,
        },
        s => s,
    };
    placed + if loot.insert(part).is_ok() { n } else { 0 }
}

/// `MoveToContainer`'s `SplitItem(maxStackSize)` of a whole `item` that `place` put in only partly: the piece becomes a
/// new item, the rest stays the player's. `Some`: what is left of it; `None`: no such split.
fn split_at_limit(world: &mut World, player: Entity, target: &mut crate::item::ItemContainer, item: &Item, part: &Item, placed: i32) -> Option<i32> {
    if part.uid != item.uid || placed >= item.amount {
        return None;
    }
    let i = target.find(item.uid)?;
    let (n, position) = (target.items[i].amount, target.items[i].position);
    let mut rest = Item { amount: item.amount - (placed - n), ..item.clone() };
    let answer = crate::plugins::stack_hooks::item_split(world, player, &rest, n);
    let uid = world.resource_mut::<NetIds>().take().0;
    let piece = crate::item::give::split_item(world.resource::<ItemDefinitions>(), &mut rest, n, uid, answer.as_ref())?;
    target.items[i] = Item { position, ..piece };
    Some(rest.amount)
}

/// The placed amount leaves the player's stack.
fn take_from_player(world: &mut World, player: Entity, uid: u64, n: i32) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let Some(c) = inv.containers.0.iter_mut().find_map(|c| super::nested::holder_mut(c, uid)) else {
        return;
    };
    let Some(i) = c.find(uid) else {
        return;
    };
    let left = c.items[i].amount - n;
    if left <= 0 {
        let _: Option<Item> = c.remove(uid);
    } else {
        c.items[i].amount = left;
        c.dirty = true;
    }
}
