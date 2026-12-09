//! Paying upkeep out of the cupboard's inventory (`BuildingPrivlidge.ApplyUpkeepPayment`).

use bevy_ecs::prelude::*;

use super::cupboard::Privilege;
use crate::entity::NetIds;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::item::moves::Containers;
use crate::item::take::{Want, splitter, take};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

fn placeholder() -> ItemContainer {
    ItemContainer::server_initialize(0, 0, 0, 0, Accept::Any)
}

fn containers(c: ItemContainer) -> Containers {
    Containers([c, placeholder(), placeholder()])
}

/// `ItemContainer.Take(list, itemid, amount)` on the cupboard's inventory, every taken item then
/// `UseItem(amount)` (used up: gone).
fn take_and_use(world: &mut World, tc: Entity, itemid: i32, amount: i32) {
    let want = Want::exact(itemid, amount);
    let answer = crate::plugins::stack_hooks::take_split(
        world,
        tc,
        |w| w.get::<LootInventory>(tc).map(|i| containers(i.0.clone())),
        |c, defs, split| {
            take(c, 0, defs, want, &mut Vec::new(), split);
        },
    );
    let Some(mut inv) = world.entity_mut(tc).take::<LootInventory>() else {
        return;
    };
    let mut cs = containers(std::mem::replace(&mut inv.0, placeholder()));
    let mut taken = Vec::new();
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut ids = world.resource_mut::<NetIds>();
        let mut split = splitter(|| ids.take().0, answer.as_ref());
        take(&mut cs, 0, &defs, want, &mut taken, &mut split);
    });
    let [c, _, _] = cs.0;
    inv.0 = c;
    inv.0.dirty = true;
    world.entity_mut(tc).insert(inv);
    for item in &taken {
        // UseItem leaves a partly used item parentless: gone either way, so only the hook matters.
        crate::plugins::item_hooks::item_use_loose(world, tc, item, item.amount);
        crate::building::pay::remove_item(world, item);
    }
}

/// port: BuildingPrivlidge.ApplyUpkeepPayment — each buffered amount's whole items are taken
/// and used; the fraction stays owed.
#[crate::probe::hit]
pub fn apply_upkeep_payment(world: &mut World, tc: Entity) {
    let Some(buffer) = world.get::<Privilege>(tc).map(|p| p.upkeep_buffer.clone()) else {
        return;
    };
    let mut left = buffer.clone();
    for (i, &(itemid, amount)) in buffer.iter().enumerate() {
        let n = crate::math::cast::f32_i32(amount);
        if n < 1 {
            continue;
        }
        take_and_use(world, tc, itemid, n);
        left[i].1 -= n as f32;
    }
    if let Some(mut p) = world.get_mut::<Privilege>(tc) {
        p.upkeep_buffer = left;
    }
}
