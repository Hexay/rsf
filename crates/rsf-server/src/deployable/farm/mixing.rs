//! `MixingTable` and `CookingWorkbench`: mixing a recipe out of the table's slots.
//! `mixing_fill`: the recipe laid out from the player's inventory; `mixing_slots`: the slots.
//! TODO(exact): `CookingWorkbench.SpawnOven` and the oven's own part in Reserved9.

use bevy_ecs::prelude::*;

use super::mixing_slots::{ordered_items, return_excess, store, water};
use super::{Timer, timer};
use crate::base::flags::{ON, RESERVED9, RESERVED10};
use crate::blueprints::{Mix, edit_mix, mix};
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::deployable::racks::env::WorldEnv;
use crate::deployable::small::saves_port::{mixing_load, mixing_save};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::item::container::Accept;
use crate::loot::LootInventory;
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

pub(super) fn state(world: &World, e: Entity) -> Mix {
    mix(world, e).unwrap_or_else(|| {
        let mut m = Mix::default();
        mixing_load(&mut m.times, world.get::<Restored>(e).and_then(|r| r.0.mixing_table.as_deref()));
        m
    })
}

pub(super) fn edit(world: &mut World, e: Entity, f: impl FnOnce(&mut Mix)) {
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
pub(super) fn stop_mixing(world: &mut World, e: Entity) {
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

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if !is_table(world, e) {
        return;
    }
    let m = state(world, e);
    let product = m.recipe.and_then(|i| recipes(world, e).get(i)?.product);
    msg.mixing_table = Some(Box::new(mixing_save(&m.times, info.for_disk, info.real_time(world), product)));
}
