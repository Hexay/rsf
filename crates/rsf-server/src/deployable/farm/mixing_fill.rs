//! `MixingTable.SV_FillInventoryForRecipe`: a recipe's ingredients from the player into the slots.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;

use super::mixing::recipes;
use super::mixing_slots::{ordered_items, removed, store, to_player};
use crate::building::pay::{get_amount, take};
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::deployable::racks::env::WorldEnv;
use crate::entity::rpc_server::RpcError;
use crate::loot::LootInventory;
use crate::math::cast::MonoClamp;
use crate::truth::ItemDefinitions;
use crate::truth::recipes::{self as port, Recipe};

/// port: MixingTable.SV_FillInventoryForRecipe
#[crate::probe::hit]
pub fn fill_for_recipe(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let index = r.i32().or_kick(rpc)?;
    let all = recipes(world, rpc.target);
    let Some(at) = usize::try_from(index).ok().filter(|&i| i < all.len()) else {
        rpc.reject("no such recipe");
        return Ok(());
    };
    let amount = r.i32().or_kick(rpc)?;
    try_fill(world, rpc, &all, at, amount);
    Ok(())
}

/// port: MixingTable.TryFillInventoryForRecipe
#[crate::probe::hit]
fn try_fill(world: &mut World, rpc: &Rpc, all: &[Recipe], at: usize, mut amount: i32) {
    if amount <= 0 {
        return;
    }
    let (e, player, recipe) = (rpc.target, rpc.player, &all[at]);
    let same = matching_inventory_recipe(world, e, all) == Some(at);
    if !can_afford(world, player, recipe, (!same).then_some(e), amount) {
        return rpc.reject("too few ingredients");
    }
    if !same {
        return_inventory(world, e, player);
    }
    for (slot, &(itemid, count)) in (0..).zip(&recipe.ingredients) {
        let has = world.get::<LootInventory>(e).and_then(|i| i.0.slot(slot).map(|k| i.0.items[k].amount)).unwrap_or(0);
        let stackable = world.resource::<ItemDefinitions>().get(itemid).map_or(1, |d| d.stackable);
        let room = (stackable - has).mono_clamp(0, stackable);
        if count * amount > room {
            amount = amount.min(room / count.max(1));
        }
    }
    if amount <= 0 {
        return rpc.reject("no room for the recipe");
    }
    for (slot, &(itemid, count)) in (0..).zip(&recipe.ingredients) {
        let n = count * amount;
        let taken = take(world, player, itemid, n);
        if taken.iter().map(|i| i.amount).sum::<i32>() < n {
            continue;
        }
        for item in taken {
            if let Some(rest) = store(world, e, item, slot) {
                crate::gather::give::give_item(world, player, rest, crate::gather::give::GiveReason::Generic);
            }
        }
    }
}

/// port: MixingTable.GetMatchingInventoryRecipe
#[crate::probe::hit]
fn matching_inventory_recipe(world: &World, e: Entity, all: &[Recipe]) -> Option<usize> {
    let (items, contiguous) = ordered_items(world, e);
    port::matching(all, &items).filter(|&(_, quantity)| contiguous && quantity > 0).map(|m| m.0)
}

/// port: MixingTable.CanPlayerAffordRecipe — `table`: what lies in it counts too.
#[crate::probe::hit]
fn can_afford(world: &World, player: Entity, recipe: &Recipe, table: Option<Entity>, amount: i32) -> bool {
    let mut cost = BTreeMap::new();
    for &(itemid, count) in &recipe.ingredients {
        *cost.entry(itemid).or_insert(0) += count * amount;
    }
    let inv = table.and_then(|e| world.get::<LootInventory>(e));
    cost.iter().all(|(&itemid, &n)| {
        let there: i32 = inv.map_or(0, |i| i.0.items.iter().filter(|i| i.itemid == itemid && !i.is_broken()).map(|i| i.amount).sum());
        get_amount(world, player, itemid) + there >= n
    })
}

/// port: MixingTable.ReturnInventory
#[crate::probe::hit]
fn return_inventory(world: &mut World, e: Entity, player: Entity) {
    let eye_level = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("dropFromEyeLevel")?.as_bool()).unwrap_or(false);
    let capacity = world.get::<LootInventory>(e).map_or(0, |i| i.0.capacity);
    for slot in 0..capacity {
        let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
        let Some(uid) = inv.0.slot(slot).map(|i| inv.0.items[i].uid) else { continue };
        let Some(item) = inv.0.remove(uid) else { continue };
        let itemid = item.itemid;
        if let Err(item) = to_player(world, item, player) {
            if eye_level {
                let at = crate::entity::player_eyes::eyes_position(world, player);
                let velocity = crate::item_physics::velocity::player_drop(world, player);
                crate::entity::world_item::drop_moving(world, item, at.into(), velocity);
            } else {
                WorldEnv::new(world).drop_from(e, item);
            }
        }
        removed(world, e, itemid);
    }
    super::bench::loot_dirty(world, e);
}
