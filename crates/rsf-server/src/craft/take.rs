//! Ingredient access over the crafter's containers (`ItemCrafter.containers`: main, then belt),
//! with redirects, over `crate::item::take`.

use crate::item::Item;
use crate::item::moves::{BELT, Containers, MAIN};
use crate::item::take::{self, Want};
use crate::truth::ItemDefinitions;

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
#[crate::probe::hit]
pub fn collect_ingredient(
    c: &mut Containers,
    defs: &ItemDefinitions,
    mut want: Want,
    collect: &mut Vec<Item>,
    new_uid: &mut dyn FnMut() -> u64,
) {
    for k in CRAFT_CONTAINERS {
        want.amount -= take::take(c, k, defs, want, collect, new_uid);
        if want.amount <= 0 {
            break;
        }
    }
}
