//! `MixingTable` and `CookingWorkbench`: mixing a recipe out of the table's slots.
//! `mixing_fill`: the recipe laid out from the player's inventory.
//! TODO(exact): items an industrial adaptor or a drop moves don't stop a mix (`OnInventoryDirty`),
//! `CookingWorkbench.SpawnOven` and the oven's own part in Reserved9.

use bevy_ecs::prelude::*;

use super::{Timer, timer};
use crate::base::flags::{ON, RESERVED9, RESERVED10};
use crate::blueprints::{Mix, edit_mix, mix};
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::deployable::racks::env::WorldEnv;
use crate::deployable::small::saves_port::{mixing_load, mixing_save};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::item::Item;
use crate::item::container::Accept;
use crate::item::moves::{BELT, MAIN};
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::truth::recipes::{self, Recipe};
use crate::truth::{ItemDefinitions, Prefabs};

/// `ItemOwnershipPhrases.MixingTable.token`.
const OWNERSHIP: &str = "ownership.mixing_table";
/// `mixTickInterval`.
const TICK: f32 = 1.0;

pub(super) fn is_table(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "MixingTable")
}

/// `Recipes.AllRecipes`; empty, and logged, when the truth has none.
pub(super) fn recipes(world: &World, e: Entity) -> Vec<Recipe> {
    let list = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("Recipes")?.as_str());
    let Some(list) = list else {
        tracing::error!("mixing table without Recipes in entities.json");
        return Vec::new();
    };
    recipes::all_recipes(&world.resource::<Prefabs>().scriptables, world.resource::<ItemDefinitions>(), list)
        .inspect_err(|e| tracing::error!("{e}"))
        .unwrap_or_default()
}

fn state(world: &World, e: Entity) -> Mix {
    mix(world, e).unwrap_or_else(|| {
        let mut m = Mix::default();
        mixing_load(&mut m.times, world.get::<Restored>(e).and_then(|r| r.0.mixing_table.as_deref()));
        m
    })
}

fn edit(world: &mut World, e: Entity, f: impl FnOnce(&mut Mix)) {
    let mut m = state(world, e);
    f(&mut m);
    edit_mix(world, e, m);
}

/// port: MixingTable.ServerInit — `CanAcceptItem` (`OnlyAcceptValidIngredients`): the recipes'
/// ingredients. Without recipes in the truth the table takes anything.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !is_table(world, e) {
        return;
    }
    let only = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("OnlyAcceptValidIngredients")?.as_bool()).unwrap_or(false);
    let valid: Vec<i32> = recipes(world, e).iter().flat_map(|r| r.ingredients.iter().map(|i| i.0)).collect();
    if let Some(mut inv) = world.get_mut::<LootInventory>(e).filter(|_| only && !valid.is_empty()) {
        inv.0.whitelist = valid;
        inv.0.accept = Accept::Mixing;
    }
}

/// `StorageContainer.Load` fills the inventory with the flags already read: a table saved mixing
/// stops there, its time left stays as saved.
pub fn post_server_load(world: &mut World, e: Entity) {
    if ctx::has(world, e, ON) && world.get::<LootInventory>(e).is_some_and(|i| !i.0.items.is_empty()) {
        ctx::set_local(world, e, ON, false);
    }
}

/// port: MixingTable.SVSwitch
#[crate::probe::hit]
pub fn switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    let e = rpc.target;
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnMixingTableToggle, e, rpc.player) || on == ctx::has(world, e, ON) {
        return Ok(());
    }
    if on {
        start_mixing(world, rpc);
    } else {
        stop_mixing(world, e);
    }
    Ok(())
}

/// port: MixingTable.StartMixing
#[crate::probe::hit]
fn start_mixing(world: &mut World, rpc: &Rpc) {
    let (e, player) = (rpc.target, rpc.player);
    let all = recipes(world, e);
    let (ordered, contiguous) = ordered_items(world, e);
    let found = recipes::matching(&all, &ordered);
    edit(world, e, |m| (m.starter, m.recipe, m.quantity) = (Some(player), found.map(|f| f.0), found.map_or(0, |f| f.1)));
    let Some((at, quantity)) = found.filter(|_| contiguous) else {
        return rpc.reject("no recipe matches");
    };
    let recipe = &all[at];
    if recipe.requires_blueprint && recipe.product.is_some_and(|p| !crate::blueprints::player::has_unlocked(world, player, p)) {
        return rpc.reject("blueprint not known");
    }
    let (now, total) = (crate::sim::realtime(world), recipe.duration * quantity as f32);
    edit(world, e, |m| {
        m.times.last_tick_timestamp = now;
        m.times.remaining_mix_time = total;
        m.times.total_mix_time = total;
    });
    return_excess(world, e, recipe, quantity, player);
    if total == 0.0 {
        return produce(world, e, recipe, quantity);
    }
    ctx::invoke_repeating(world, e, timer(Timer::MixTick), TICK, TICK);
    set_on(world, e, true, Some(recipe));
    ctx::update_now(world, e);
}

/// port: MixingTable.StopMixing
#[crate::probe::hit]
fn stop_mixing(world: &mut World, e: Entity) {
    if !ctx::has(world, e, ON) {
        return;
    }
    let all = recipes(world, e);
    let recipe = state(world, e).recipe.and_then(|i| all.get(i));
    set_on(world, e, false, recipe);
    edit(world, e, |m| {
        (m.recipe, m.quantity) = (None, 0);
        m.times.remaining_mix_time = 0.0;
    });
    ctx::cancel(world, e, timer(Timer::MixTick));
    ctx::update_now(world, e);
}

/// port: MixingTable.TickMix
#[crate::probe::hit]
pub fn tick(world: &mut World, e: Entity) {
    let m = state(world, e);
    let all = recipes(world, e);
    let Some(recipe) = m.recipe.and_then(|i| all.get(i)) else { return stop_mixing(world, e) };
    let now = crate::sim::realtime(world);
    edit(world, e, |m| {
        m.times.last_tick_timestamp = now;
        m.times.remaining_mix_time -= TICK;
    });
    ctx::update_now(world, e);
    if m.times.remaining_mix_time - TICK <= 0.0 {
        return produce(world, e, recipe, m.quantity);
    }
    ctx::rearm(world, e, timer(Timer::MixTick), TICK);
}

/// port: CookingWorkbench.OnFlagsChanged — with the `SetFlagLocal(On)` behind it: a dish raises
/// Reserved9, a tea Reserved10. `recipe`: `currentRecipe`.
#[crate::probe::hit]
fn set_on(world: &mut World, e: Entity, on: bool, recipe: Option<&Recipe>) {
    if !ctx::set_local(world, e, ON, on) || !ctx::is(world, e, "CookingWorkbench") {
        return;
    }
    let Some(product) = recipe.and_then(|r| r.product) else { return };
    let dish = world.resource::<ItemDefinitions>().get(product).is_some_and(|d| d.mods.iter().any(|m| m.kind == "ItemModCookingWorkbench"));
    ctx::set(world, e, if dish { RESERVED9 } else { RESERVED10 }, on);
}

/// port: MixingTable.ProduceItem
#[crate::probe::hit]
fn produce(world: &mut World, e: Entity, recipe: &Recipe, quantity: i32) {
    let Some(product) = recipe.product else { return };
    edit(world, e, |m| m.times.pending_item_id = product);
    stop_mixing(world, e);
    consume(world, e, recipe, quantity);
    create_items(world, e, recipe, product, quantity);
}

/// port: MixingTable.ConsumeInventory
#[crate::probe::hit]
fn consume(world: &mut World, e: Entity, recipe: &Recipe, quantity: i32) {
    for (slot, &(_, count)) in (0..).zip(&recipe.ingredients) {
        let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
        let Some(i) = inv.0.slot(slot) else { continue };
        inv.0.dirty = true;
        let n = count * quantity;
        let item = &mut inv.0.items[i];
        let uid = item.uid;
        let used_up = if water(item).is_some() {
            if let Some(c) = item.contents.as_mut()
                && crate::item::take::use_item(&mut c.items[0], n)
            {
                c.items.remove(0);
            }
            false
        } else {
            crate::item::take::use_item(item, n)
        };
        if used_up && let Some(gone) = inv.0.remove(uid) {
            crate::building::pay::remove_item(world, &gone);
        }
    }
    super::bench::loot_dirty(world, e);
}

/// port: MixingTable.CreateRecipeItems — `currentProductionItem` passes `CanAcceptItem`.
#[crate::probe::hit]
fn create_items(world: &mut World, e: Entity, recipe: &Recipe, product: i32, quantity: i32) {
    let stackable = world.resource::<ItemDefinitions>().get(product).map_or(1, |d| d.stackable);
    let starter = state(world, e).starter.filter(|&p| world.get_entity(p).is_ok());
    let mut left = quantity * recipe.product_count;
    if let Some(mut inv) = world.get_mut::<LootInventory>(e).filter(|i| i.0.accept == Accept::Mixing) {
        inv.0.whitelist.push(product);
    }
    while left > 0 {
        let n = left.min(stackable);
        let Some(mut item) = crate::item_create::create(world, product, n) else { break };
        if let Some(p) = starter {
            crate::item_create::set_ownership_by(world, &mut item, p, OWNERSHIP);
        }
        if let Some(rest) = store(world, e, item, -1) {
            WorldEnv::new(world).drop_from(e, rest);
        }
        left -= n;
    }
    if let Some(mut inv) = world.get_mut::<LootInventory>(e).filter(|i| i.0.accept == Accept::Mixing) {
        inv.0.whitelist.pop();
    }
}

/// `item.MoveToContainer(inventory, slot)` onto a stack or into a free slot; what did not fit.
pub(super) fn store(world: &mut World, e: Entity, item: Item, slot: i32) -> Option<Item> {
    let amount = item.amount;
    let placed = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<LootInventory>(e)?;
        let n = crate::loot::deposit::place(&defs, &mut inv.0, item.clone(), slot, &mut crate::item::gate::Gate::open());
        inv.0.dirty |= n > 0;
        Some(n)
    });
    super::bench::loot_dirty(world, e);
    let left = amount - placed.unwrap_or(0);
    (left > 0).then_some(Item { amount: left, ..item })
}

/// port: MixingTable.ReturnExcessItems
#[crate::probe::hit]
fn return_excess(world: &mut World, e: Entity, recipe: &Recipe, quantity: i32, player: Entity) {
    for (slot, &(_, count)) in (0..).zip(&recipe.ingredients) {
        let uid = world.resource_mut::<crate::entity::NetIds>().take().0;
        let part = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let mut inv = world.get_mut::<LootInventory>(e)?;
            let i = inv.0.slot(slot)?;
            let excess = inv.0.items[i].amount - count * quantity;
            let part = crate::item::give::split_item(&defs, &mut inv.0.items[i], excess, uid, None)?;
            inv.0.dirty = true;
            Some(part)
        });
        if let Some(part) = part
            && let Err(part) = to_player(world, part, player)
        {
            WorldEnv::new(world).drop_from(e, part);
        }
    }
    super::bench::loot_dirty(world, e);
}

/// `MoveToContainer(containerMain) || MoveToContainer(containerBelt)`.
pub(super) fn to_player(world: &mut World, item: Item, player: Entity) -> Result<(), Item> {
    if world.get::<PlayerInventory>(player).is_none() {
        return Err(item);
    }
    let mut env = WorldEnv::new(world);
    env.give(item, player, MAIN, -1).or_else(|item| env.give(item, player, BELT, -1))
}

/// port: MixingTable.GetItemWaterAmount — the liquid in a one-slot bottle: (itemid, amount).
#[crate::probe::hit]
pub fn water(item: &Item) -> Option<(i32, i32)> {
    const LIQUID: i32 = 2;
    let c = item.contents.as_ref().filter(|c| c.capacity == 1 && c.allowed_contents == LIQUID)?;
    c.items.first().filter(|i| i.amount > 0).map(|i| (i.itemid, i.amount))
}

/// port: MixingTable.GetOrderedContainerItems — `(itemid, amount)` up to the first gap; `false`: more after it.
#[crate::probe::hit]
pub(super) fn ordered_items(world: &World, e: Entity) -> (Vec<(i32, i32)>, bool) {
    let Some(LootInventory(inv)) = world.get::<LootInventory>(e) else { return (Vec::new(), true) };
    let slots: Vec<Option<usize>> = (0..inv.capacity).map(|s| inv.slot(s)).collect();
    let filled = slots.iter().take_while(|s| s.is_some()).count();
    let items = slots.iter().take(filled).flatten().map(|&i| water(&inv.items[i]).unwrap_or((inv.items[i].itemid, inv.items[i].amount)));
    (items.collect(), slots.iter().skip(filled).all(Option::is_none))
}

/// The table `player` has open, and its items (uid, itemid, amount, slot).
pub struct Watch(Entity, Vec<(u64, i32, i32, i32)>);

fn contents(world: &World, e: Entity) -> Vec<(u64, i32, i32, i32)> {
    world.get::<LootInventory>(e).map_or_else(Vec::new, |i| i.0.items.iter().map(|i| (i.uid, i.itemid, i.amount, i.position)).collect())
}

/// Before a `MoveItem`: see `moved`.
pub fn watch(world: &World, player: Entity) -> Option<Watch> {
    let e = world.get::<Looting>(player)?.source.filter(|&e| is_table(world, e))?;
    Some(Watch(e, contents(world, e)))
}

/// port: MixingTable.OnInventoryDirty, OnItemAddedOrRemoved — after a `MoveItem` that changed the
/// table: a mix stops, and taking out the product clears `pendingItemId`.
#[crate::probe::hit]
pub fn moved(world: &mut World, before: Option<Watch>) {
    let Some(Watch(e, before)) = before else { return };
    let after = contents(world, e);
    for gone in before.iter().filter(|b| !after.iter().any(|a| a.0 == b.0)) {
        removed(world, e, gone.1);
    }
    if after != before {
        stop_mixing(world, e);
    }
}

/// `OnItemAddedOrRemoved(item, added: false)`.
pub(super) fn removed(world: &mut World, e: Entity, itemid: i32) {
    if state(world, e).times.pending_item_id == itemid {
        edit(world, e, |m| m.times.pending_item_id = 0);
        ctx::update_now(world, e);
    }
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if !is_table(world, e) {
        return;
    }
    let m = state(world, e);
    let product = m.recipe.and_then(|i| recipes(world, e).get(i)?.product);
    msg.mixing_table = Some(Box::new(mixing_save(&m.times, info.for_disk, info.real_time(world), product)));
}
