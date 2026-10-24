//! The oven cook loop: `BaseOvenWorkQueue.RunJob` (0.5 s steps), `BaseOven.Cook` (fuel,
//! `IncreaseCookTime`), `ConsumeFuel` (byproducts) and `ItemModCookable.CycleCooking`, plus the
//! oven side of `Item.MoveToContainer` that cooked items and deposits go through.

use bevy_ecs::prelude::*;

use super::oven::{
    self, ITEM_COOKING, ITEM_ON_FIRE, Oven, can_stack, cooking_temperature, find_burnable, ideal_slot,
    item_filter, ranges, stop_cooking,
};
use super::flags::{self, RESERVED8};
use crate::entity::Networkable;
use crate::item::Item;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::sim::{SimRng, SimTime};
use crate::truth::ItemDefinitions;
use crate::truth::base_fields::OvenFields;

/// `BaseOven.UpdateRate`.
const UPDATE_RATE: f32 = 0.5;

/// port: BaseOvenWorkQueue.RunJob — every frame, each queued oven cooks whole 0.5 s steps.
pub fn tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = world
        .query::<(Entity, &Networkable, &Oven)>()
        .iter(world)
        .filter(|(_, _, o)| o.queued && now - o.last_cook > UPDATE_RATE)
        .map(|(e, n, _)| (n.id.0, e))
        .collect();
    due.sort_unstable();
    for (_, e) in due {
        let Some(mut o) = world.get_mut::<Oven>(e) else {
            continue;
        };
        let n = ((now - o.last_cook) / UPDATE_RATE).floor();
        o.last_cook += n * UPDATE_RATE;
        cook(world, e, UPDATE_RATE * n);
    }
}

/// `ItemContainer.MarkDirty` since the looters were last told (`onDirty` → `PlayerLoot.MarkDirty`).
#[derive(Component, Debug, Default)]
pub struct ContainerDirty;

/// `Item.MarkDirty` of one of the oven's items (or the container's own).
pub fn touch(world: &mut World, e: Entity) {
    if let Some(mut c) = world.get_mut::<LootInventory>(e) {
        c.0.dirty = true;
    }
    world.entity_mut(e).insert(ContainerDirty);
}

/// The oven's items, mutably, with the definitions.
fn with_items<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut Vec<Item>, &ItemDefinitions) -> R) -> Option<R> {
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<LootInventory>(e)?;
        Some(f(&mut inv.0.items, &defs))
    })
}

/// port: BaseOven.Cook — paused (`Reserved8`) does nothing; no fuel stops; inputs flagged
/// Cooking; `IncreaseCookTime(dt × smeltSpeed)`; the fuel burns `dt × temperature / 200`.
pub fn cook(world: &mut World, e: Entity, dt: f32) {
    let Some(f) = oven::fields(world, e) else {
        return;
    };
    if flags::has(world, e, RESERVED8) {
        return;
    }
    let Some(fuel) = find_burnable(world, e, &f) else {
        return stop_cooking(world, e);
    };
    let (input, output, _) = ranges(&f);
    let flagged = with_items(world, e, |items, _| {
        let mut any = false;
        for i in items.iter_mut().filter(|i| i.position >= input && i.position < output) {
            any |= !i.has_flag(ITEM_COOKING);
            i.flags |= ITEM_COOKING;
        }
        any
    });
    if flagged == Some(true) {
        touch(world, e);
    }
    increase_cook_time(world, e, &f, dt * f.smelt_speed as f32);
    let burnt = with_items(world, e, |items, _| {
        let i = items.iter_mut().find(|i| i.uid == fuel)?;
        i.fuel -= dt * (cooking_temperature(&f) / 200.0);
        let lit = !i.has_flag(ITEM_ON_FIRE);
        i.flags |= ITEM_ON_FIRE;
        Some((lit, i.fuel <= 0.0))
    });
    let (lit, out) = burnt.flatten().unwrap_or_default();
    if lit {
        touch(world, e);
    }
    if out {
        consume_fuel(world, e, &f, fuel);
    }
    mark_looters(world, e);
}

/// port: BaseOven.IncreaseCookTime — `amount` shared between the Cooking items; each cycles.
fn increase_cook_time(world: &mut World, e: Entity, f: &OvenFields, amount: f32) {
    let cooking: Vec<u64> = world
        .get::<LootInventory>(e)
        .map(|c| c.0.items.iter().filter(|i| i.has_flag(ITEM_COOKING)).map(|i| i.uid).collect())
        .unwrap_or_default();
    let delta = amount / cooking.len() as f32;
    for uid in cooking {
        cycle_cooking(world, e, f, uid, delta);
    }
}

/// port: ItemModCookable.CycleCooking — at the oven's temperature: `cookTimeLeft -= delta`;
/// past zero, `1 + ⌊overflow / cookTime⌋` items cook into `amountOfBecome` each (a fractional
/// remainder rolled), onto a stack with room or a new item (dropped, oven full, if none fits).
fn cycle_cooking(world: &mut World, e: Entity, f: &OvenFields, uid: u64, delta: f32) {
    let temp = if oven::is_on(world, e) { cooking_temperature(f) } else { 15.0 };
    let Some(item) = world.get::<LootInventory>(e).and_then(|c| c.0.items.iter().find(|i| i.uid == uid).cloned()) else {
        return;
    };
    let Some(c) = world
        .resource::<ItemDefinitions>()
        .get(item.itemid)
        .and_then(|d| d.base.as_ref()?.cookable.clone())
    else {
        return;
    };
    let set = |world: &mut World, f: &dyn Fn(&mut Item)| {
        with_items(world, e, |items, _| items.iter_mut().filter(|i| i.uid == uid).for_each(f));
    };
    if !c.can_be_cooked_at(temp) || item.cook_time < 0.0 {
        if c.set_cooking_flag && item.has_flag(ITEM_COOKING) {
            set(world, &|i| i.flags &= !ITEM_COOKING);
            touch(world, e);
        }
        return;
    }
    if c.set_cooking_flag && !item.has_flag(ITEM_COOKING) {
        set(world, &|i| i.flags |= ITEM_COOKING);
        touch(world, e);
    }
    let left = item.cook_time - delta;
    if left > 0.0 {
        set(world, &|i| i.cook_time = left);
        if (item.cook_time / 5.0).floor() != (left / 5.0).floor() {
            touch(world, e);
        }
        return;
    }
    let over = -left;
    let mut a = 1 + (over / c.cook_time).floor() as i32;
    a = a.min(item.amount);
    let next = c.cook_time - over % c.cook_time;
    with_items(world, e, |items, _| {
        if item.amount > a {
            if let Some(i) = items.iter_mut().find(|i| i.uid == uid) {
                i.amount -= a;
                i.cook_time = next;
            }
        } else {
            items.retain(|i| i.uid != uid);
        }
    });
    touch(world, e);
    if item.amount <= a {
        on_removed(world, e);
    }
    let Some(become_id) = c
        .become_on_cooked
        .as_deref()
        .and_then(|n| world.resource::<ItemDefinitions>().by_name(n).map(|d| (d.itemid, d.stackable)))
    else {
        return;
    };
    let total = c.amount_of_become * a as f32;
    let mut n = total.floor() as i32;
    if total != n as f32 && world.resource_mut::<SimRng>().value() < total - n as f32 {
        n += 1;
    }
    if n > 0 {
        add_product(world, e, f, become_id, n);
    }
}

/// A cooked product or byproduct: onto the first same-item stack with room (`amount + n <
/// stackable`), else a new item moved in (twice), else dropped and `OvenFull`.
fn add_product(world: &mut World, e: Entity, f: &OvenFields, (itemid, stackable): (i32, i32), n: i32) {
    let stacked = with_items(world, e, |items, _| {
        let s = items.iter_mut().find(|i| i.itemid == itemid && i.amount + n < stackable)?;
        s.amount += n;
        Some(())
    });
    if stacked.flatten().is_some() {
        return touch(world, e);
    }
    let Some(item) = crate::gather::give::create(world, itemid, n) else {
        return;
    };
    let rest = match move_into(world, e, f, item, -1, false) {
        Ok(()) => return,
        Err(i) => move_into(world, e, f, i, -1, false),
    };
    if let Err(item) = rest {
        stop_cooking(world, e);
        let at = crate::entity::bounds::position(world, e).unwrap_or_default() + rsf_physics::v3(0.0, 1.0, 0.0);
        crate::entity::world_item::drop(world, item, at.into());
    }
}

/// port: BaseOven.ConsumeFuel — the byproduct when `Random.Range(0, 1) > byproductChance`; the
/// last unit removes the fuel, else `fuel = fuelAmount` and one is used.
fn consume_fuel(world: &mut World, e: Entity, f: &OvenFields, uid: u64) {
    let Some(item) = world.get::<LootInventory>(e).and_then(|c| c.0.items.iter().find(|i| i.uid == uid).cloned()) else {
        return;
    };
    let Some(b) = world
        .resource::<ItemDefinitions>()
        .get(item.itemid)
        .and_then(|d| d.base.as_ref()?.burnable.clone())
    else {
        return;
    };
    let byproduct = b
        .byproduct_item
        .as_deref()
        .and_then(|n| world.resource::<ItemDefinitions>().by_name(n).map(|d| (d.itemid, d.stackable)));
    if let Some(bp) = byproduct.filter(|_| f.allow_byproduct_creation)
        && world.resource_mut::<SimRng>().range(0.0, 1.0) > b.byproduct_chance
    {
        add_product(world, e, f, bp, b.byproduct_amount);
    }
    touch(world, e);
    if item.amount <= 1 {
        with_items(world, e, |items, _| items.retain(|i| i.uid != uid));
        on_removed(world, e);
        return;
    }
    with_items(world, e, |items, _| {
        if let Some(i) = items.iter_mut().find(|i| i.uid == uid) {
            i.fuel = b.fuel_amount;
            i.amount -= 1;
        }
    });
}

/// port: Item.MoveToContainer into an oven — `target` -1 resolves to the highest stackable
/// slot, then `GetIdealSlot`, then the first free slot `CanMoveTo` (ItemFilter) accepts; an
/// occupied slot stacks (an auto-placed remainder moves on) and never swaps (TODO). The part
/// that did not move comes back.
pub fn move_into(world: &mut World, e: Entity, f: &OvenFields, mut item: Item, target: i32, by_player: bool) -> Result<(), Item> {
    let Some(c) = world.get::<LootInventory>(e).map(|c| c.0.clone()) else {
        return Err(item);
    };
    let auto = target == -1;
    let mut target = target;
    if auto {
        for s in c.items.iter().filter(|s| s.itemid == item.itemid) {
            if s.position > target && can_stack(s, &item) && s.amount < c.max_stackable(s) {
                target = s.position;
            }
        }
        if target == -1 {
            target = ideal_slot(world, f, &c, &item);
        }
        if target == -1 {
            target = (0..c.capacity)
                .find(|&i| c.slot(i).is_none() && item_filter(world, f, &item, i, by_player))
                .unwrap_or(-1);
        }
    }
    if target == -1 || target >= c.capacity || !item_filter(world, f, &item, target, by_player) {
        return Err(item);
    }
    if let Some(si) = c.slot(target) {
        let s = &c.items[si];
        let max = c.max_stackable(s);
        if !can_stack(s, &item) || s.amount >= max {
            return Err(item);
        }
        let n = (max - s.amount).min(item.amount);
        with_items(world, e, |items, _| items[si].amount += n);
        touch(world, e);
        item.amount -= n;
        if item.amount <= 0 {
            return Ok(());
        }
        return if auto { move_into(world, e, f, item, -1, by_player) } else { Err(item) };
    }
    item.position = target;
    let uid = item.uid;
    with_items(world, e, |items, _| items.push(item));
    on_added(world, e, uid);
    Ok(())
}

/// port: BaseOven.OnItemAddedOrRemoved (added) — `cookTimeLeft = cookTime`, OnFire / Cooking
/// cleared; `UpdateIsCooking`.
pub fn on_added(world: &mut World, e: Entity, uid: u64) {
    with_items(world, e, |items, defs| {
        if let Some(i) = items.iter_mut().find(|i| i.uid == uid) {
            if let Some(c) = defs.get(i.itemid).and_then(|d| d.base.as_ref()?.cookable.as_ref()) {
                i.cook_time = c.cook_time;
            }
            i.flags &= !(ITEM_ON_FIRE | ITEM_COOKING);
        }
    });
    touch(world, e);
    oven::update_is_cooking(world, e);
}

/// port: BaseOven.OnItemAddedOrRemoved (removed): `UpdateIsCooking`.
pub fn on_removed(world: &mut World, e: Entity) {
    oven::update_is_cooking(world, e);
}

/// `ItemContainer.onDirty` → `PlayerLoot.MarkDirty` of everyone looting the oven, once dirty.
pub fn mark_looters(world: &mut World, e: Entity) {
    if world.entity_mut(e).take::<ContainerDirty>().is_none() {
        return;
    }
    let looters: Vec<Entity> = world
        .query::<(Entity, &Looting)>()
        .iter(world)
        .filter(|(_, l)| l.source == Some(e))
        .map(|(p, _)| p)
        .collect();
    for p in looters {
        crate::loot::panel::mark_dirty(world, p);
    }
}
