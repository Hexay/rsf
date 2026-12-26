//! The placing half of [`super::deposit`]: stacks, free slots, and what stays with the player.

use bevy_ecs::prelude::*;

use crate::entity::NetIds;
use crate::entity::inventory::PlayerInventory;
use crate::item::gate::Gate;
use crate::item::{Item, ItemContainer, Ownership};
use crate::truth::ItemDefinitions;

/// How much of `part` goes in: into `slot`, onto a stack of it there; auto-placed (`slot` -1) onto the last
/// stack with room, a remainder trying again (`MoveToContainer`'s `flag` retry), else the first free slot, which takes
/// `maxStackSize` at most: the piece there still has `part`'s uid and shares ([`split_at_limit`] splits it).
/// `part` keeps what did not fit. `gate`: OnMaxStackable's answers.
pub fn place(defs: &ItemDefinitions, loot: &mut ItemContainer, part: &mut Item, slot: i32, gate: &mut Gate) -> i32 {
    let mut placed = 0;
    loop {
        let c: &ItemContainer = loot;
        let stack = c
            .items
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                (slot == -1 || s.position == slot) && s.itemid == part.itemid && {
                    let max = gate.max_stack(c, s);
                    s.amount < max && s.can_stack(defs, max, part)
                }
            })
            .max_by_key(|(_, s)| s.position)
            .map(|(i, _)| i);
        let Some(i) = stack else { break };
        let n = (gate.max_stack(loot, &loot.items[i]) - loot.items[i].amount).min(part.amount);
        loot.items[i].amount += n;
        loot.items[i].keep_shorter_times(defs, part);
        part.migrate_ownership(&mut loot.items[i], n);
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
    let mut piece = Item { amount: n, ..part.clone() };
    // MoveToContainer without a slot: the first free one CanMoveTo accepts
    piece.position = match slot {
        -1 => match (0..loot.capacity).find(|&i| loot.slot(i).is_none() && loot.can_accept_item(defs, &piece, i)) {
            Some(i) => i,
            None => return placed,
        },
        s => s,
    };
    if loot.insert(piece).is_err() {
        return placed;
    }
    part.amount -= n;
    placed + n
}

/// `MoveToContainer`'s `SplitItem(maxStackSize)` of a whole `item` that [`place`] put in only partly (`left` did not fit):
/// the piece becomes a new item, the rest stays the player's. `Some`: that rest; `None`: no such split.
pub(super) fn split_at_limit(world: &mut World, player: Entity, target: &mut ItemContainer, item: &Item, left: &Item) -> Option<Item> {
    if left.uid != item.uid || left.amount <= 0 {
        return None;
    }
    let i = target.find(item.uid)?;
    let (n, position) = (target.items[i].amount, target.items[i].position);
    let mut rest = Item { amount: left.amount + n, ..left.clone() };
    let answer = crate::plugins::stack_hooks::item_split(world, player, &rest, n);
    let uid = world.resource_mut::<NetIds>().take().0;
    let piece = crate::item::give::split_item(world.resource::<ItemDefinitions>(), &mut rest, n, uid, answer.as_ref())?;
    target.items[i] = Item { position, ..piece };
    Some(rest)
}

/// `MoveItem`'s `SplitItem(amount)` of `holder`'s `item`: what moves, and what the source keeps (`None`: all of it moves).
pub(crate) fn split_part(world: &mut World, holder: Entity, item: &Item, amount: i32) -> (Item, Option<Item>) {
    let answer = crate::plugins::stack_hooks::item_split(world, holder, item, amount);
    if amount >= item.amount {
        return (item.clone(), None);
    }
    let uid = world.resource_mut::<NetIds>().take().0;
    let mut kept = item.clone();
    match crate::item::give::split_item(world.resource::<ItemDefinitions>(), &mut kept, amount, uid, answer.as_ref()) {
        Some(part) => (part, Some(kept)),
        None => (item.clone(), None),
    }
}

/// The source after the move: `left` of the part did not fit. `item.amount += item2.amount` gives back no shares.
pub(crate) fn source_after(kept: Option<Item>, left: Item) -> Item {
    match kept {
        Some(k) => Item { amount: k.amount + left.amount, ..k },
        None => left,
    }
}

/// The player's stack `uid` after the move: `left` of it with `shares`, or gone.
pub(crate) fn leave_with_player(world: &mut World, player: Entity, uid: u64, left: i32, shares: Option<Vec<Ownership>>) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let Some(c) = inv.containers.0.iter_mut().find_map(|c| super::nested::holder_mut(c, uid)) else {
        return;
    };
    let Some(i) = c.find(uid) else {
        return;
    };
    if left <= 0 {
        let _: Option<Item> = c.remove(uid);
    } else {
        c.items[i].amount = left;
        c.items[i].ownership = shares;
        c.dirty = true;
    }
}
