//! `Item.MoveToContainer`'s swap branch for a whole loot item dropped on an occupied player slot:
//! the occupant goes to the loot item's old slot.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use super::panel::mark_dirty;
use super::source;
use crate::deployable::display::shopfront_items;
use crate::deployable::farm::workbench_upgrades;
use crate::entity::held_parent::{on_entered_loot, on_given_to_player, on_left_loot, on_left_player, on_put_in_loot};
use crate::entity::inventory::PlayerInventory;
use crate::item::give::split_item;
use crate::item::{Item, ItemContainer};
use crate::truth::ItemDefinitions;

/// port: Item.MoveToContainer (swap) — `uid` (all of it) from `src`'s container into the player's
/// container `to` at `slot`. `false` when it is no swap (empty slot, a stackable match) and the
/// caller's stack/move path runs; `true` when the swap ran or `CanMoveTo` refused it.
#[crate::probe::hit]
pub fn from_loot(world: &mut World, player: Entity, src: Entity, uid: u64, to: usize, slot: i32) -> bool {
    let Some(item) = source::get(world, player, src).and_then(|c| c.find(uid).map(|i| c.items[i].clone())) else {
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
        None => source::get(world, player, src).is_some_and(|c| {
            !c.is_locked() && c.can_accept_item(world.resource::<ItemDefinitions>(), &occupant, item.position)
        }),
    };
    let in_ok = world
        .get::<PlayerInventory>(player)
        .is_some_and(|inv| inv.containers.0[to].can_accept_item(world.resource::<ItemDefinitions>(), &item, slot));
    if !back_ok || !in_ok || workbench_upgrades::blocked_by_clearance(world, src, occupant.itemid) {
        return true;
    }
    let into = world.get::<PlayerInventory>(player).map_or(0, |inv| inv.containers.0[to].uid);
    if !crate::plugins::item_hooks::can_accept_item(world, into, &item, slot, Some(player))
        || !crate::plugins::item_hooks::accepts_into(world, src, &occupant, item.position, Some(player))
    {
        return true;
    }
    if shopfront_items::swapped_back(world, src, player, [uid, occupant.uid]) {
        return true;
    }
    let limit = source::get(world, player, src).map_or(0, |c| c.max_stack_size);
    let home = |w: &mut World, f: &mut dyn FnMut(&mut ItemContainer)| {
        if let Some(mut inv) = w.get_mut::<PlayerInventory>(player) {
            f(&mut inv.containers.0[to]);
        }
    };
    if !shed_excess(world, player, src, &occupant, limit, &home) {
        return true;
    }
    let Some(mut moved) = source::get_mut(world, player, src).and_then(|mut c| c.remove(uid)) else {
        return true;
    };
    workbench_upgrades::on_item_added_or_removed(world, src, item.itemid, item.position, false);
    let Some(mut out) = world.get_mut::<PlayerInventory>(player).and_then(|mut inv| inv.containers.0[to].remove(occupant.uid)) else {
        return true;
    };
    crate::base::storage::taken_out(world, src, &mut moved, false);
    on_left_loot(world, &moved);
    out.position = item.position;
    moved.position = slot;
    let owner = source::entity_owner(world, src);
    on_entered_loot(world, &mut out, owner);
    let out_uid = out.uid;
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        _ = inv.containers.0[to].insert(moved);
    }
    if let Some(mut c) = source::get_mut(world, player, src) {
        _ = c.insert(out);
        c.dirty = true;
    }
    workbench_upgrades::on_item_added_or_removed(world, src, occupant.itemid, item.position, true);
    if oven.is_some() {
        crate::base::storage::after_take(world, src, &item, true);
        crate::base::cook::on_added(world, src, out_uid);
    }
    super::container_io::on_fuse_added_or_removed(world, src);
    crate::missions::acquire::on_items_added(world);
    on_given_to_player(world, player, uid);
    crate::deployable::signs::decor::on_fish_added_or_removed(world, src);
    crate::deployable::on_inventory_dirty(world, src);
    mark_dirty(world, player);
    true
}

/// The swap's `SplitItem` of what the slot's `occupant` has over the other container's `maxStackSize` (`limit`): a new
/// item in a free slot of its own container (`home`, `player`'s or `src`'s; no stacking, no swap). `false`: no slot, the
/// swap is refused.
fn shed_excess(world: &mut World, player: Entity, src: Entity, occupant: &Item, limit: i32, home: &Home) -> bool {
    let n = occupant.amount - limit;
    if limit <= 0 || n <= 0 {
        return true;
    }
    let mut free = false;
    home(world, &mut |c| free = (0..c.capacity).any(|s| !c.slot_taken(s)));
    if !free {
        return false;
    }
    let answer = crate::plugins::stack_hooks::item_split(world, player, occupant, n);
    let uid = world.resource_mut::<crate::entity::NetIds>().take().0;
    let mut kept = occupant.clone();
    let Some(mut piece) = split_item(world.resource::<ItemDefinitions>(), &mut kept, n, uid, answer.as_ref()) else { return false };
    crate::item_create::on_item_created(world, &mut piece);
    let mut parts = Some((kept, piece));
    home(world, &mut |c| {
        if let (Some(i), Some((kept, piece))) = (c.find(occupant.uid), parts.take()) {
            c.items[i] = kept;
            _ = c.insert(Item { position: -1, ..piece });
        }
    });
    if world.get::<PlayerInventory>(player).is_some_and(|i| super::nested::item(&i.containers, uid).is_some()) {
        on_given_to_player(world, player, uid);
    } else {
        crate::entity::nested_loot::entered_box(world, Some(player), src, uid);
    }
    true
}

type Home<'a> = dyn Fn(&mut World, &mut dyn FnMut(&mut ItemContainer)) + 'a;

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
    let occupant = source::get(world, player, src).and_then(|c| {
        let t = super::nested::container(c, container)?;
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
        (true, None) => {
            super::deposit_place::split_refused(world, player, src, &item, amount);
            return true;
        }
    };
    let defs = world.resource::<ItemDefinitions>();
    let back_ok = world
        .get::<PlayerInventory>(player)
        .filter(|inv| !inv.containers.0.iter().any(|c| super::nested::closed_backpack(c, defs, from)))
        .and_then(|inv| super::nested::find(&inv.containers, from))
        .is_some_and(|c| c.can_accept_item(defs, &occupant, back_slot));
    if !back_ok || !crate::plugins::item_hooks::can_accept_item(world, from, &occupant, back_slot, Some(player)) {
        return true;
    }
    if shopfront_items::swapped_back(world, src, player, [uid, occupant.uid]) {
        return true;
    }
    let limit = world.get::<PlayerInventory>(player).and_then(|inv| super::nested::find(&inv.containers, from)).map_or(0, |c| c.max_stack_size);
    let home = |w: &mut World, f: &mut dyn FnMut(&mut ItemContainer)| {
        if let Some(mut l) = source::get_mut(w, player, src)
            && let Some(t) = super::nested::container_mut(&mut l, container)
        {
            f(t);
        }
    };
    if !shed_excess(world, player, src, &occupant, limit, &home) {
        return true;
    }
    let mut out = occupant;
    home(world, &mut |t| {
        if let Some(i) = t.find(out.uid) {
            out = t.items[i].clone();
        }
    });
    let (mut part, kept) = super::deposit_place::split_part(world, player, &item, amount.mono_clamp(1, item.amount));
    on_left_player(world, &mut part);
    on_left_loot(world, &out);
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return true };
    let Some(c) = inv.containers.0.iter_mut().find_map(|c| super::nested::container_mut(c, from)) else { return true };
    if let Some(k) = kept {
        if let Some(i) = c.find(uid) {
            c.items[i] = k;
        }
    } else {
        c.remove(uid);
    }
    out.position = back_slot;
    let (out_uid, out_id) = (out.uid, out.itemid);
    _ = c.insert(out);
    c.dirty = true;
    part.position = slot;
    let root = source::get(world, player, src).is_some_and(|c| c.uid == container);
    let owner = source::entity_owner(world, src).filter(|_| root);
    // TODO(exact): vanilla parents `out` to the player before this
    on_put_in_loot(world, &part, owner);
    home(world, &mut |t| _ = t.remove(out_uid));
    if root {
        workbench_upgrades::on_item_added_or_removed(world, src, out_id, slot, false);
    }
    let part_uid = part.uid;
    let mut part = Some(part);
    home(world, &mut |t| _ = part.take().map(|p| t.insert(p)));
    if !root {
        crate::entity::nested_loot::entered_box(world, Some(player), src, part_uid);
        // removed, then added
        (0..2).for_each(|_| crate::entity::nested_loot::box_mods_changed(world, player, src, container));
    }
    if root {
        workbench_upgrades::on_item_added_or_removed(world, src, item.itemid, slot, true);
    }
    super::container_io::on_fuse_added_or_removed(world, src);
    on_given_to_player(world, player, out_uid);
    if root {
        crate::deployable::signs::decor::on_fish_added_or_removed(world, src);
        crate::deployable::on_inventory_dirty(world, src);
    }
    mark_dirty(world, player);
    true
}
