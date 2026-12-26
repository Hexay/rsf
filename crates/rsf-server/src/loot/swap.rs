//! `Item.MoveToContainer`'s swap branch for a whole loot item dropped on an occupied player slot:
//! the occupant goes to the loot item's old slot.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use super::LootInventory;
use super::panel::mark_dirty;
use crate::entity::held_parent::{on_entered_loot, on_given_to_player};
use crate::entity::inventory::PlayerInventory;
use crate::truth::ItemDefinitions;

/// port: Item.MoveToContainer (swap) — `uid` (all of it) from `src`'s container into the player's
/// container `to` at `slot`. `false` when it is no swap (empty slot, a stackable match) and the
/// caller's stack/move path runs; `true` when the swap ran or `CanMoveTo` refused it.
#[crate::probe::hit]
pub fn from_loot(world: &mut World, player: Entity, src: Entity, uid: u64, to: usize, slot: i32) -> bool {
    let Some(item) = world.get::<LootInventory>(src).and_then(|c| c.0.find(uid).map(|i| c.0.items[i].clone())) else {
        return false;
    };
    let Some((occupant, max)) = world.get::<PlayerInventory>(player).and_then(|inv| {
        let c = &inv.containers.0[to];
        c.slot(slot).map(|i| (c.items[i].clone(), c.max_stackable(&c.items[i])))
    }) else {
        return false;
    };
    if occupant.can_stack(world.resource::<ItemDefinitions>(), max, &item) {
        return false;
    }
    let oven = crate::base::oven::fields(world, src);
    let back_ok = match &oven {
        Some(_) => {
            let pid = crate::deployable::ctx::net_id(world, player);
            crate::base::oven::item_filter(world, src, &occupant, item.position, Some(pid))
        }
        None => world.get::<LootInventory>(src).is_some_and(|c| {
            !c.0.is_locked() && c.0.can_accept_item(world.resource::<ItemDefinitions>(), &occupant, item.position)
        }),
    };
    let in_ok = world
        .get::<PlayerInventory>(player)
        .is_some_and(|inv| inv.containers.0[to].can_accept_item(world.resource::<ItemDefinitions>(), &item, slot));
    if !back_ok || !in_ok {
        return true;
    }
    let into = world.get::<PlayerInventory>(player).map_or(0, |inv| inv.containers.0[to].uid);
    if !crate::plugins::item_hooks::can_accept_item(world, into, &item, slot, Some(player))
        || !crate::plugins::item_hooks::accepts_into(world, src, &occupant, item.position, Some(player))
    {
        return true;
    }
    let Some(mut moved) = world.get_mut::<LootInventory>(src).and_then(|mut c| c.0.remove(uid)) else {
        return true;
    };
    let Some(mut out) = world.get_mut::<PlayerInventory>(player).and_then(|mut inv| inv.containers.0[to].remove(occupant.uid)) else {
        return true;
    };
    crate::base::storage::taken_out(world, src, &mut moved, false);
    out.position = item.position;
    moved.position = slot;
    on_entered_loot(world, &mut out, Some(src));
    let out_uid = out.uid;
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        _ = inv.containers.0[to].insert(moved);
    }
    if let Some(mut c) = world.get_mut::<LootInventory>(src) {
        _ = c.0.insert(out);
        c.0.dirty = true;
    }
    if oven.is_some() {
        crate::base::storage::after_take(world, src, &item, true);
        crate::base::cook::on_added(world, src, out_uid);
    }
    on_given_to_player(world, player, uid);
    crate::deployable::signs::decor::on_fish_added_or_removed(world, src);
    mark_dirty(world, player);
    true
}

/// port: Item.MoveToContainer (swap) from the player side — the player's item `uid` dropped on
/// the occupied `slot` of the loot container `container` (the looted one or one nested in it):
/// the occupant goes to the player item's slot. A partial `amount` is `PlayerInventory.MoveItem`'s
/// split first: the part takes a free slot of its own container (no stacking, no swap; none free
/// and it merges back) and swaps from there. `false` when it is no swap (a free slot, a stackable
/// match); `true` when the swap ran or was refused.
#[crate::probe::hit]
pub fn to_loot(world: &mut World, player: Entity, src: Entity, container: u64, uid: u64, slot: i32, amount: i32) -> bool {
    let Some((from, item)) = world.get::<PlayerInventory>(player).and_then(|inv| {
        let from = super::nested::parent(&inv.containers, uid)?;
        Some((from.uid, from.items[from.find(uid)?].clone()))
    }) else {
        return false;
    };
    let occupant = world.get::<LootInventory>(src).and_then(|l| {
        let t = super::nested::container(&l.0, container)?;
        t.slot(slot).map(|i| (t.items[i].clone(), t.max_stackable(&t.items[i])))
    });
    let Some((occupant, max)) = occupant else { return false };
    if occupant.can_stack(world.resource::<ItemDefinitions>(), max, &item) {
        return false;
    }
    let split = amount.mono_clamp(1, item.amount) < item.amount;
    let free = world.get::<PlayerInventory>(player).and_then(|inv| {
        let c = super::nested::find(&inv.containers, from)?;
        (0..c.capacity).find(|&s| !c.slot_taken(s))
    });
    let back_slot = match (split, free) {
        (false, _) => item.position,
        (true, Some(s)) => s,
        (true, None) => return true,
    };
    let defs = world.resource::<ItemDefinitions>();
    let back_ok = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| super::nested::find(&inv.containers, from))
        .is_some_and(|c| c.can_accept_item(defs, &occupant, back_slot));
    if !back_ok || !crate::plugins::item_hooks::can_accept_item(world, from, &occupant, back_slot, Some(player)) {
        return true;
    }
    let mut part = item.clone();
    if split {
        part.amount = amount;
        part.uid = world.resource_mut::<crate::entity::NetIds>().take().0;
        part.held_entity = 0;
    }
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return true };
    let Some(c) = inv.containers.0.iter_mut().find_map(|c| super::nested::container_mut(c, from)) else { return true };
    if split {
        if let Some(i) = c.find(uid) {
            c.items[i].amount -= amount;
        }
    } else {
        c.remove(uid);
    }
    let mut out = occupant;
    out.position = back_slot;
    let out_uid = out.uid;
    _ = c.insert(out);
    c.dirty = true;
    part.position = slot;
    let root = world.get::<LootInventory>(src).is_some_and(|l| l.0.uid == container);
    on_entered_loot(world, &mut part, root.then_some(src));
    if let Some(mut l) = world.get_mut::<LootInventory>(src)
        && let Some(t) = super::nested::container_mut(&mut l.0, container)
    {
        t.remove(out_uid);
        _ = t.insert(part);
    }
    on_given_to_player(world, player, out_uid);
    if root {
        crate::deployable::signs::decor::on_fish_added_or_removed(world, src);
    }
    mark_dirty(world, player);
    true
}
