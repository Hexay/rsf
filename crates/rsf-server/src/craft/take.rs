//! Ingredient access over the crafter's containers (`ItemCrafter.containers`: main, then belt),
//! with redirects, over `crate::item::take`.

use bevy_ecs::prelude::*;

use crate::entity::NetIds;
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;
use crate::item::moves::{BELT, Containers, MAIN};
use crate::item::take::{self, Split, Want};
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprint;

/// `PlayerInventory.Initialize`: `crafting.AddContainer(containerMain)`, then the belt.
pub const CRAFT_CONTAINERS: [usize; 2] = [MAIN, BELT];

/// port: ItemCrafter.DoesHaveUsableItem → ItemContainer.GetAmount (redirects allowed)
#[crate::probe::hit]
pub fn usable_amount(c: &Containers, defs: &ItemDefinitions, itemid: i32) -> i32 {
    CRAFT_CONTAINERS
        .iter()
        .map(|&k| take::amount(&c.0[k], defs, itemid, true))
        .sum()
}

/// port: ItemCrafter.DoesHaveOKConditionItem → ItemContainer.GetOkConditionAmount
#[crate::probe::hit]
pub fn ok_condition_amount(c: &Containers, defs: &ItemDefinitions, itemid: i32) -> i32 {
    CRAFT_CONTAINERS
        .iter()
        .map(|&k| take::ok_condition_amount(&c.0[k], defs, itemid, true))
        .sum()
}

/// port: ItemCrafter.CollectIngredient — main, then belt, until the amount is met.
#[crate::probe::hit(vector = skip("split: a dyn FnMut callback"))]
pub fn collect_ingredient(
    c: &mut Containers,
    defs: &ItemDefinitions,
    mut want: Want,
    collect: &mut Vec<Item>,
    split: &mut Split,
) {
    for k in CRAFT_CONTAINERS {
        want.amount -= take::take(c, k, defs, want, collect, split);
        if want.amount <= 0 {
            break;
        }
    }
}

/// port: ItemCrafter.CollectIngredients — each item leaves the player with its held entity.
/// TODO(exact): `CollectedForCrafting` unloads guns, flame throwers and chainsaws and empties an item's contents.
#[crate::probe::hit]
pub fn collect_ingredients(world: &mut World, player: Entity, bp: &Blueprint, amount: i32) -> Vec<Item> {
    let mut list = Vec::new();
    for (itemid, n) in bp.ingredients() {
        let want = Want { itemid, amount: n * amount, take_broken: false, redirect: true };
        let answer = crate::plugins::stack_hooks::take_split(
            world,
            player,
            |w| w.get::<PlayerInventory>(player).map(|i| i.containers.clone()),
            |c, defs, split| collect_ingredient(c, defs, want, &mut Vec::new(), split),
        );
        world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            world.resource_scope(|world, mut ids: Mut<NetIds>| {
                let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return };
                let mut split = take::splitter(|| ids.take().0, answer.as_ref());
                collect_ingredient(&mut inv.containers, &defs, want, &mut list, &mut split);
            });
        });
    }
    for item in &mut list {
        crate::entity::held_parent::on_left_player(world, item);
    }
    list
}
