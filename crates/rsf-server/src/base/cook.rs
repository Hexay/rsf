//! The oven cook loop: `BaseOvenWorkQueue.RunJob` (0.5 s steps), `BaseOven.Cook` (fuel,
//! `IncreaseCookTime`), `ConsumeFuel` (byproducts) and `ItemModCookable.CycleCooking`.

use bevy_ecs::prelude::*;

use super::flags::{self, RESERVED8};
use super::oven::{
    self, ITEM_COOKING, ITEM_ON_FIRE, Oven, cooking_temperature, find_burnable, ranges, stop_cooking,
};
pub use super::oven_items::{mark_looters, move_into, on_added, on_removed, touch};
use super::oven_items::with_items;
use crate::entity::Networkable;
use crate::item::cooking;
use crate::loot::LootInventory;
use crate::sim::SimTime;
use crate::truth::ItemDefinitions;
use crate::truth::base_fields::OvenFields;

/// `BaseOven.UpdateRate`.
const UPDATE_RATE: f32 = 0.5;

/// port: BaseOvenWorkQueue.RunJob — every frame, each queued oven cooks whole 0.5 s steps.
#[crate::probe::hit]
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

/// port: BaseOven.Cook — paused (`Reserved8`) does nothing; no fuel stops; inputs flagged
/// Cooking; `IncreaseCookTime(dt × smeltSpeed)`; the fuel burns `dt × temperature / 200`.
#[crate::probe::hit]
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
#[crate::probe::hit]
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
#[crate::probe::hit]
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
    let s = cooking::step(&c, &item, temp, delta);
    let applied = with_items(world, e, |items, _| {
        let i = items.iter().position(|i| i.uid == uid)?;
        let out = cooking::apply(&mut items[i], s);
        if items[i].amount <= 0 {
            items.remove(i);
        }
        Some(out)
    });
    let Some((dirty, cooked)) = applied.flatten() else {
        return;
    };
    if dirty {
        touch(world, e);
    }
    let Some(a) = cooked else {
        return;
    };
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
    let n = cooking::become_amount(&c, a, || crate::rand::value(world, "ItemModCookable.CycleCooking"));
    if n > 0 {
        add_product(world, e, f, become_id, n);
    }
}

/// A cooked product or byproduct: onto the first same-item stack with room (`amount + n <
/// stackable`), else a new item moved in (twice), else `OvenFull` and dropped at the
/// container's drop point.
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
        let (at, velocity) = crate::loot::drop_point(world, e);
        crate::entity::world_item::drop_moving(world, item, at.into(), velocity);
    }
}

/// port: BaseOven.ConsumeFuel — the byproduct when `Random.Range(0, 1) > byproductChance`; the
/// last unit removes the fuel, else `fuel = fuelAmount` and one is used.
#[crate::probe::hit]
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
        && crate::rand::range(world, "BaseOven.ConsumeFuel", 0.0, 1.0) > b.byproduct_chance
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

