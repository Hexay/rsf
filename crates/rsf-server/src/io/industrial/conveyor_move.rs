//! The item side of `RunConveyor`: ItemContainer's industrial counts and pre-check, and
//! `Item.MoveToContainer(container, slot, allowStack: true, allowSwap: false)` between storages.

use bevy_ecs::prelude::*;

use super::conveyor_filter::category;
use crate::item::container::ItemContainer;
use crate::item::give::split_data;
use crate::item::removes::{ItemRemoves, Removal};
use crate::item::{Item, bp_target};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// `Item.condition` (0 without one).
pub fn condition(i: &Item) -> f32 {
    i.condition.map_or(0.0, |c| c.0)
}

/// `Item.IsRemoved()`: queued for `DoRemoves`, still listed.
pub fn is_removed(world: &World, e: Entity, uid: u64) -> bool {
    world.get_resource::<ItemRemoves>().is_some_and(|r| r.0.contains(&Removal::Loot(e, uid)))
}

fn redirect(defs: &ItemDefinitions, itemid: i32) -> Option<i32> {
    defs.get(itemid).and_then(|d| d.redirect_of)
}

/// port: ItemContainer.GetTotalItemAmount
#[crate::probe::hit]
pub fn total_item_amount(defs: &ItemDefinitions, c: &ItemContainer, key: &Item, (lo, hi): (i32, i32)) -> i32 {
    let (bp, r) = (bp_target(key), redirect(defs, key.itemid));
    c.items
        .iter()
        .filter(|i| (lo..=hi).contains(&i.position))
        .filter(|i| {
            if bp != 0 {
                return bp_target(i) == bp;
            }
            let ri = redirect(defs, i.itemid);
            i.itemid == key.itemid || ri == Some(key.itemid) || r == Some(i.itemid) || (ri.is_some() && ri == r)
        })
        .map(|i| i.amount)
        .sum()
}

/// port: ItemContainer.GetTotalCategoryAmount
#[crate::probe::hit]
pub fn total_category_amount(defs: &ItemDefinitions, c: &ItemContainer, cat: i32, (lo, hi): (i32, i32)) -> i32 {
    (lo..=hi).filter_map(|j| c.slot(j)).map(|k| &c.items[k]).filter(|i| category(defs, i.itemid) == Some(cat)).map(|i| i.amount).sum()
}

/// port: ItemContainer.HasAnyWithSpace
#[crate::probe::hit]
pub fn has_any_with_space(c: &ItemContainer, itemid: i32) -> bool {
    c.items.iter().any(|i| i.itemid == itemid && i.amount > 0 && i.amount < i.stackable)
}

/// port: ItemContainer.QuickIndustrialPreCheck (fakeSlots 0) — `Some(found slot or -1)` to go on.
#[crate::probe::hit]
pub fn quick_industrial_pre_check(world: &World, e: Entity, c: &ItemContainer, key: &Item, (lo, hi): (i32, i32)) -> Option<i32> {
    let defs = world.resource::<ItemDefinitions>();
    let mut taken = 0;
    for i in c.items.iter().filter(|i| (lo..=hi).contains(&i.position)) {
        taken += 1;
        if i.amount >= i.stackable || is_removed(world, e, i.uid) {
            continue;
        }
        let same = if bp_target(key) != 0 { bp_target(i) == bp_target(key) } else { i.itemid == key.itemid };
        if same && (i.instance_data.is_none() || i.can_stack(defs, c.max_stackable(i), key)) {
            return Some(i.position);
        }
    }
    (taken < hi - lo + 1).then_some(-1)
}

/// The item being moved: listed in a storage, or loose (a split part).
pub enum Mover<'a> {
    Listed(Entity, u64),
    Loose(&'a mut Option<Item>),
}

fn mover_item(world: &World, m: &Mover) -> Option<Item> {
    match m {
        Mover::Listed(e, uid) => {
            let c = &world.get::<LootInventory>(*e)?.0;
            c.find(*uid).map(|k| c.items[k].clone())
        }
        Mover::Loose(i) => (*i).clone(),
    }
}

/// Sets the mover's amount (and ownership, as `migrate_ownership` left it).
fn put_back(world: &mut World, m: &mut Mover, item: Item) {
    match m {
        Mover::Listed(e, uid) => {
            if let Some(mut c) = world.get_mut::<LootInventory>(*e)
                && let Some(k) = c.0.find(*uid)
            {
                c.0.items[k] = item;
                c.0.dirty = true;
            }
        }
        Mover::Loose(i) => **i = Some(item),
    }
}

/// Takes the mover out of its storage (`RemoveFromContainer`).
fn take(world: &mut World, m: &mut Mover) -> Option<Item> {
    match m {
        Mover::Listed(e, uid) => world.get_mut::<LootInventory>(*e)?.0.remove(*uid),
        Mover::Loose(i) => i.take(),
    }
}

/// port: Item.MoveToContainer(dst, slot, allowStack: true, ignoreStackLimit: false, null,
/// allowSwap: false) — into storage `dst`'s slot `j`.
#[crate::probe::hit]
pub fn move_to_slot(world: &mut World, mut m: Mover, dst: Entity, j: i32) -> bool {
    let Some(mut item) = mover_item(world, &m) else { return false };
    let accepts = {
        let defs = world.resource::<ItemDefinitions>();
        world.get::<LootInventory>(dst).is_some_and(|c| c.0.can_accept_item(defs, &item, j) && j < c.0.capacity)
    };
    if !accepts {
        return false;
    }
    let slot2 = world.get::<LootInventory>(dst).and_then(|c| c.0.slot(j).map(|k| c.0.items[k].clone()));
    if let Some(mut s2) = slot2 {
        let (max, stacks, spoils) = {
            let defs = world.resource::<ItemDefinitions>();
            let max = world.get::<LootInventory>(dst).map_or(0, |c| c.0.max_stackable(&s2));
            (max, s2.can_stack(defs, max, &item), defs.get(item.itemid).is_some_and(|d| d.spoil_hours.is_some()))
        };
        if !stacks || s2.amount >= max {
            return false;
        }
        let n = (max - s2.amount).min(item.amount);
        s2.amount += n;
        if spoils && let (Some(a), Some(b)) = (s2.instance_data.as_mut(), item.instance_data.as_ref()) {
            a.data_float = a.data_float.min(b.data_float);
            a.refrigerated_seconds = a.refrigerated_seconds.min(b.refrigerated_seconds);
        }
        item.amount -= n;
        item.migrate_ownership(&mut s2, n);
        if let Some(mut c) = world.get_mut::<LootInventory>(dst)
            && let Some(k) = c.0.find(s2.uid)
        {
            c.0.items[k] = s2;
            c.0.dirty = true;
        }
        if item.amount <= 0 {
            take(world, &mut m);
            return true;
        }
        put_back(world, &mut m, item);
        return false;
    }
    let max_stack = world.get::<LootInventory>(dst).map_or(0, |c| c.0.max_stack_size);
    if max_stack > 0 && max_stack < item.amount {
        let Some(part) = split(world, &mut m, max_stack) else { return true };
        let mut loose = Some(part);
        move_to_slot(world, Mover::Loose(&mut loose), dst, j);
        return true;
    }
    if world.get::<LootInventory>(dst).is_none_or(|c| c.0.is_full()) {
        return false;
    }
    let Some(mut item) = take(world, &mut m) else { return false };
    item.position = j;
    world.get_mut::<LootInventory>(dst).is_some_and(|mut c| c.0.insert(item).is_ok())
}

/// port: Item.SplitItem — `n` off the mover as a new item (`ItemManager.CreateByItemID`).
#[crate::probe::hit]
pub fn split(world: &mut World, m: &mut Mover, n: i32) -> Option<Item> {
    let mut src = mover_item(world, m)?;
    if n <= 0 || n >= src.amount {
        return None;
    }
    src.amount -= n;
    let mut out = crate::item_create::create(world, src.itemid, n)?;
    out.skin = src.skin;
    src.migrate_ownership(&mut out, n);
    split_data(world.resource::<ItemDefinitions>().get(src.itemid)?, &src, &mut out);
    put_back(world, m, src);
    Some(out)
}

/// `ConVar.Server.industrialAllowQuickMove`.
const ALLOW_QUICK_MOVE: bool = true;

/// The quick move onto `found`'s stack, else a split of `n` (when the stack is bigger) moved into
/// the first slot of `range` that is free or holds a non-full stack of it. `(moved, amount2,
/// the split part)`; `used_up` (`flag2`) when the quick move emptied `key`.
#[allow(clippy::too_many_arguments)]
pub fn attempt_move(world: &mut World, used_up: &mut bool, (src, dst): (Entity, Entity), key: &Item, found: i32, n: i32, (lo, hi): (i32, i32)) -> (bool, i32, Option<Item>) {
    let target = world.get::<LootInventory>(dst).and_then(|d| d.0.slot(found).map(|k| (k, d.0.items[k].clone(), d.0.max_stackable(&d.0.items[k]))));
    if let Some((k, item3, max)) = target.filter(|_| ALLOW_QUICK_MOVE && found >= 0)
        && !is_removed(world, dst, item3.uid)
        && item3.itemid == key.itemid
        && item3.uid != key.uid
        && item3.can_stack(world.resource::<ItemDefinitions>(), max, key)
    {
        let n6 = n.min(item3.stackable - item3.amount);
        if let Some(mut d) = world.get_mut::<LootInventory>(dst) {
            d.0.items[k].amount += n6;
            d.0.dirty = true;
        }
        let emptied = world.get_mut::<LootInventory>(src).is_some_and(|mut s| {
            let gone = s.0.find(key.uid).is_some_and(|j| crate::item::take::use_item(&mut s.0.items[j], n6));
            s.0.dirty |= !gone && n6 > 0;
            gone
        });
        if emptied {
            crate::item::removes::queue_loot(world, src, key.uid);
            *used_up = true;
        }
        return (true, n6, None);
    }
    let mut part = (key.amount > n).then(|| split(world, &mut Mover::Listed(src, key.uid), n)).flatten();
    let amount = part.as_ref().map_or(key.amount, |p| p.amount);
    let mut moved = false;
    for j in lo..=hi {
        let blocked = world.get::<LootInventory>(dst).and_then(|d| d.0.slot(j).map(|k| &d.0.items[k])).is_some_and(|i5| i5.itemid != key.itemid || condition(i5) != condition(key) || i5.amount >= i5.stackable);
        if blocked {
            continue;
        }
        let m = if part.is_some() { Mover::Loose(&mut part) } else { Mover::Listed(src, key.uid) };
        if move_to_slot(world, m, dst, j) {
            moved = true;
            break;
        }
    }
    (moved, amount, part)
}
