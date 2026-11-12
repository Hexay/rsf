//! `rsf.call` / `rsf.give` on an oven (data/scenarios/ovens.txt).

use bevy_ecs::prelude::*;

use super::oven::{self, Oven};
use crate::truth::ItemDefinitions;

/// `StartCooking` / `StopCooking`; `None` when `e` is no oven or `method` is another.
pub fn call(world: &mut World, e: Entity, method: &str) -> Option<String> {
    world.get::<Oven>(e)?;
    match method {
        "StartCooking" => oven::start_cooking(world, e),
        "StopCooking" => oven::stop_cooking(world, e),
        _ => return None,
    }
    Some(String::new())
}

/// The tap's give: `ItemManager.CreateByName` + `MoveToContainer(inventory, slot)` (no player).
pub fn give(world: &mut World, e: Entity, shortname: &str, amount: i32, slot: i32) -> Option<bool> {
    world.get::<Oven>(e)?;
    let itemid = world.resource::<ItemDefinitions>().by_name(shortname).map(|d| d.itemid);
    let item = itemid.and_then(|id| crate::item_create::create(world, id, amount));
    Some(item.is_some_and(|i| super::oven_items::move_into(world, e, i, slot, None).is_ok()))
}
