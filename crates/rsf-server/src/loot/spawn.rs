//! `LootSpawn.SpawnIntoContainer`: the weighted tree rolled into a container, or handed out item by item.

use bevy_ecs::prelude::*;

use super::{create, move_or_remove};
use crate::item::{Item, ItemContainer};
use crate::rand;
use crate::truth::ItemDefinitions;
use crate::truth::loot::LootSpawn;

const SPAWN_INTO: &str = "LootSpawn.SpawnIntoContainer";

/// One top-level call into `c` (`rand::with_span`).
pub(super) fn spawn_into(world: &mut World, spawn: &LootSpawn, c: &mut ItemContainer) {
    let max_stack = c.max_stack_size;
    spawn_items(world, spawn, max_stack, &mut |world, item| {
        move_or_remove(world, None, c, item);
    });
}

/// One top-level call whose items go to `sink` (`ownership`, the containers and the drop are the caller's); `max_stack`
/// is the container's `maxStackSize`.
pub(crate) fn spawn_items(world: &mut World, spawn: &LootSpawn, max_stack: i32, sink: &mut dyn FnMut(&mut World, Item)) {
    rand::with_span(world, SPAWN_INTO, |world| roll(world, spawn, max_stack, sink));
}

/// port: LootSpawn.SpawnIntoContainer — a weighted sub-category (`1 + extraSpawns` times),
/// else each ranged item in stacks (the tree comes era-filtered: `truth::loot`); no game-mode
/// weights or blueprints (TODO).
#[crate::probe::hit]
fn roll(world: &mut World, spawn: &LootSpawn, max_stack: i32, sink: &mut dyn FnMut(&mut World, Item)) {
    if !spawn.sub.is_empty() {
        let mut total: i32 = spawn.sub.iter().map(|s| s.0).sum();
        let r = rand::range_int_as(world, SPAWN_INTO, "LootSpawn.SubCategoryIntoContainer", 0, total);
        for (weight, extra, cat) in &spawn.sub {
            total -= weight;
            if r >= total {
                for _ in 0..1 + extra {
                    roll(world, cat, max_stack, sink);
                }
                return;
            }
        }
        return;
    }
    for ri in &spawn.items {
        let mut n = if ri.max_amount > ri.amount {
            crate::math::cast::f32_i32(rand::range_as(world, SPAWN_INTO, "ItemAmountRanged.GetAmount", ri.amount, ri.max_amount))
        } else {
            crate::math::cast::f32_i32(ri.amount)
        };
        let Some(stack) = world.resource::<ItemDefinitions>().by_name(&ri.item).map(|d| d.stackable) else { continue };
        let stack = if max_stack > 0 { stack.min(max_stack) } else { stack };
        let mut tries = 0;
        while n > 0 && tries < 20 {
            tries += 1;
            let Some(item) = create(world, &ri.item, n.min(stack).max(1)) else { break };
            n -= item.amount;
            sink(world, item);
        }
    }
}
