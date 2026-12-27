//! `Recycler` at work: the switch and what each tick takes apart (Recycler.cs:167-483).
//! Measured on type 0 without a powergrid buff (out/botfarm/recycle-v1/r1); types 1 and 2, the buffs and worn inputs
//! are only read.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::grid_queue::set_flag_sent;
use super::recycler_config;
use crate::base::flags::ON;
use crate::blueprints::{edit_recycling, last_looter, recycling};
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::deployable::farm::mixing_slots::store;
use crate::deployable::farm::{Timer, bench, timer};
use crate::entity::broadcast::vis_entities_collide;
use crate::entity::player::{Player, flags, life};
use crate::entity::rpc_server::RpcError;
use crate::item::Item;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::math::cast::f32_i32;
use crate::truth::ItemDefinitions;
use crate::truth::blueprint_recycle::Recycled;
use crate::truth::blueprints::Blueprints;

/// `ItemOwnershipPhrases.Recycler.token`.
const OWNERSHIP: &str = "ownership.recycled";
/// `Layers.Mask.Player_Server`.
const PLAYER_MASK: i32 = 131_072;
const INPUTS: std::ops::Range<i32> = 0..6;
const OUTPUTS: std::ops::Range<i32> = 6..12;

fn slot(world: &World, e: Entity, at: i32) -> Option<Item> {
    let inv = &world.get::<LootInventory>(e)?.0;
    inv.slot(at).map(|i| inv.items[i].clone())
}

/// port: Recycler.CanBeRecycled
#[crate::probe::hit]
fn can_be_recycled(world: &World, item: &Item) -> bool {
    world.resource::<Blueprints>().recycled(item.itemid).is_some()
        && world.resource::<ItemDefinitions>().get(item.itemid).is_some_and(|d| d.category != "Food")
}

/// port: Recycler.RecyclerItemFilter — only what it takes apart into an input slot, and unslotted only with one free.
/// It replaces `StorageContainer.ItemFilter`'s answer (the last delegate of a combined one counts).
#[crate::probe::hit]
pub fn item_filter(world: &World, e: Entity, item: &Item, target: i32) -> bool {
    let Some(LootInventory(inv)) = world.get::<LootInventory>(e) else { return false };
    let inputs = f32_i32((inv.capacity as f32 * 0.5).ceil());
    if target == -1 && (0..inputs).all(|i| inv.slot_taken(i)) {
        return false;
    }
    target >= inputs || can_be_recycled(world, item)
}

/// The first input slot with something to recycle.
fn first_recyclable(world: &World, e: Entity) -> Option<(i32, Item)> {
    INPUTS.filter_map(|i| Some((i, slot(world, e, i)?))).find(|(_, item)| can_be_recycled(world, item))
}

/// port: Recycler.HasRecyclable
#[crate::probe::hit]
fn has_recyclable(world: &World, e: Entity) -> bool {
    first_recyclable(world, e).is_some()
}

/// port: Recycler.SVSwitch
#[crate::probe::hit]
pub fn sv_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    let e = rpc.target;
    if on == ctx::has(world, e, ON) {
        return Ok(());
    }
    let one_user = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("onlyOneUser")?.as_bool()).unwrap_or(false);
    if one_user && world.get::<Looting>(rpc.player).and_then(|l| l.source) != Some(e) {
        rpc.reject("not looting it");
    } else if on && recycler_config::is_unpowered(world, e) {
        rpc.reject("no power");
    } else if on && !has_recyclable(world, e) {
        rpc.reject("nothing to recycle");
    } else if on {
        super::recycler_input::collect_all(world, e, rpc.player);
        start_recycling(world, e);
    } else {
        stop_recycling(world, e);
    }
    Ok(())
}

fn effect(world: &mut World, e: Entity, field: &str) {
    let path = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(field)?.as_str().map(str::to_owned));
    if let Some(path) = path {
        crate::combat::effects::run_on(world, &path, e, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
}

/// port: Recycler.StartRecycling
#[crate::probe::hit]
fn start_recycling(world: &mut World, e: Entity) {
    if ctx::has(world, e, ON) {
        return;
    }
    let Some((efficiency, duration)) = recycler_config::stats(world, e) else {
        return tracing::error!("recycler: no efficiency and duration in the truth's powergridstages.json, it stays off");
    };
    edit_recycling(world, e, |r| (r.efficiency, r.duration) = (efficiency, duration));
    ctx::invoke_repeating(world, e, timer(Timer::RecycleThink), duration, duration);
    effect(world, e, "startSound");
    set_flag_sent(world, e, ON, true);
}

/// port: Recycler.StopRecycling
#[crate::probe::hit]
pub fn stop_recycling(world: &mut World, e: Entity) {
    ctx::cancel(world, e, timer(Timer::RecycleThink));
    if !ctx::has(world, e, ON) {
        return;
    }
    effect(world, e, "stopSound");
    set_flag_sent(world, e, ON, false);
}

/// port: Recycler.RecycleThink — re-armed first: a repeating invoke stays pending while it runs.
#[crate::probe::hit]
pub fn recycle_think(world: &mut World, e: Entity) {
    let duration = recycling(world, e).duration;
    ctx::rearm(world, e, timer(Timer::RecycleThink), duration);
    let spilled = first_recyclable(world, e).is_some_and(|(at, item)| recycle(world, e, at, &item));
    if spilled || !has_recyclable(world, e) {
        stop_recycling(world, e);
    }
}

/// RecycleThink's body for the input `item` in slot `at`; `true`: an ingredient fell out.
fn recycle(world: &mut World, e: Entity, at: i32, item: &Item) -> bool {
    let Some(bp) = world.resource::<Blueprints>().recycled(item.itemid) else { return false };
    let Recycled { scrap, stat, amount_to_create: create, ingredients } = bp;
    let max_stack = world.get::<LootInventory>(e).map_or(item.stackable, |i| i.0.max_stackable(item));
    let new_max = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.max_condition);
    let mut efficiency = recycling(world, e).efficiency;
    let condition = item.condition.zip(new_max).map(|((now, max), new)| (now / max, max / new));
    if let Some((left, max)) = condition {
        efficiency = (efficiency * (left * max).clamp(0.1, 1.0)).clamp(0.0, 1.0);
    }
    let count = if item.amount > 1 { f32_i32((item.amount as f32).min(max_stack as f32 * 0.1).ceil()) } else { 1 };
    if scrap > 0 {
        let left = condition.filter(|_| max_stack == 1).map(|c| c.0);
        give_scrap(world, e, (scrap * count) as f32, left, efficiency);
    }
    if !stat.is_empty() {
        count_stat(world, e, &stat, count);
    }
    consume(world, e, at, count);
    let mut spilled = false;
    let scrap_id = world.resource::<ItemDefinitions>().by_name("scrap").map(|d| d.itemid);
    for (itemid, amount) in ingredients.into_iter().filter(|i| Some(i.0) != scrap_id) {
        let exact = amount as f32 / create as f32 * efficiency * count as f32;
        let mut n = f32_i32(exact.floor());
        let part = exact - n as f32;
        // float.Epsilon: Mono's smallest denormal
        if part > f32::from_bits(1) && crate::rand::range(world, "Recycler.RecycleThink", 0.0, 1.0) <= part {
            n += 1;
        }
        let stackable = world.resource::<ItemDefinitions>().get(itemid).map_or(1, |d| d.stackable);
        while n > 0 {
            let stack = n.min(stackable);
            spilled |= !produce(world, e, itemid, stack);
            n -= stack;
        }
    }
    spilled
}

/// `RecycleStat` for everyone awake within 3 m who has `e` open.
fn count_stat(world: &mut World, e: Entity, stat: &str, count: i32) {
    let at = crate::entity::bounds::world_frame(world, e).0;
    for p in vis_entities_collide(world, at, 3.0, PLAYER_MASK) {
        let awake = world.get::<Player>(p).is_some_and(|p| p.lifestate == life::ALIVE && !p.has(flags::SLEEPING));
        if awake && world.get::<Looting>(p).is_some_and(|l| l.source == Some(e)) {
            crate::entity::life_story::add_life_stat(world, p, stat, count);
        }
    }
}

/// `scrapFromRecycle` at `efficiency`, the fractions carried over (`scrapRemainder`). `left`: `conditionNormalized` of an unstackable input.
fn give_scrap(world: &mut World, e: Entity, base: f32, left: Option<f32>, efficiency: f32) {
    let exact = left.map_or(base, |c| base * c) * (efficiency / 0.5);
    let mut n = f32_i32(exact.floor());
    edit_recycling(world, e, |r| {
        r.scrap_remainder += exact - n as f32;
        if r.scrap_remainder >= 1.0 {
            let whole = f32_i32(r.scrap_remainder.floor());
            r.scrap_remainder -= whole as f32;
            n += whole;
        }
    });
    if n >= 1
        && let Some(scrap) = world.resource::<ItemDefinitions>().by_name("scrap").map(|d| d.itemid)
    {
        produce(world, e, scrap, n);
    }
}

/// `slot.UseItem(count)`.
fn consume(world: &mut World, e: Entity, at: i32, count: i32) {
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let Some(i) = inv.0.slot(at) else { return };
    inv.0.dirty = true;
    let item = &mut inv.0.items[i];
    let uid = item.uid;
    if crate::item::take::use_item(item, count)
        && let Some(gone) = inv.0.remove(uid)
    {
        crate::building::pay::remove_item(world, &gone);
    }
    bench::loot_dirty(world, e);
}

/// `ItemManager.Create`, owned by the last looter, into an output slot; `false`: it fell out.
fn produce(world: &mut World, e: Entity, itemid: i32, amount: i32) -> bool {
    let Some(mut item) = crate::item_create::create(world, itemid, amount) else { return true };
    if let Some(p) = last_looter(world, e) {
        crate::item_create::set_ownership_by(world, &mut item, p, OWNERSHIP);
    }
    move_item_to_output(world, e, item)
}

/// port: Recycler.MoveItemToOutput
#[crate::probe::hit]
fn move_item_to_output(world: &mut World, e: Entity, mut item: Item) -> bool {
    let mut into = None;
    for at in OUTPUTS {
        let Some(room) = room(world, e, at, &item) else {
            into = Some(at);
            break;
        };
        let Some(room) = room else { continue };
        if item.amount <= room {
            into = Some(at);
            break;
        }
        top_up(world, e, at, room);
        crate::item::take::use_item(&mut item, room);
    }
    if let Some(at) = into {
        match store(world, e, item, at) {
            None => return true,
            Some(rest) => item = rest,
        }
    }
    let (pos, q) = crate::entity::bounds::world_frame(world, e);
    let velocity = crate::entity::hierarchy_port::inherited_drop_velocity(world, e) + crate::math::unity::rotate(q, Vec3 { x: 0.0, y: 0.0, z: 1.0 }) * 2.0;
    crate::entity::world_item::drop_moving(world, item, (pos + Vec3 { x: 0.0, y: 2.0, z: 0.0 }).into(), velocity);
    false
}

/// Output slot `at` for `item`: `None` free, else what still fits on its stack, `Some(None)` when they don't stack.
fn room(world: &World, e: Entity, at: i32, item: &Item) -> Option<Option<i32>> {
    let inv = &world.get::<LootInventory>(e)?.0;
    let there = &inv.items[inv.slot(at)?];
    let max = inv.max_stackable(there);
    Some(there.can_stack(world.resource::<ItemDefinitions>(), max, item).then_some(max - there.amount))
}

/// `slot.amount += n`: no ownership share, as vanilla.
fn top_up(world: &mut World, e: Entity, at: i32, n: i32) {
    if let Some(mut inv) = world.get_mut::<LootInventory>(e)
        && let Some(i) = inv.0.slot(at)
    {
        inv.0.items[i].amount += n;
        inv.0.dirty = true;
    }
    bench::loot_dirty(world, e);
}
