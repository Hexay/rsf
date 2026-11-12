//! An oven's container side: `Item.MoveToContainer` into it (startup contents, player deposits),
//! `OnItemAddedOrRemoved` for items players move in and out, and dirty tracking for its looters.

use bevy_ecs::prelude::*;
use rsf_deploy::ovens;

use super::oven_model::{item_of, with_model};
use crate::item::Item;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;

/// `ItemContainer.MarkDirty` since the looters were last told (`onDirty` → `PlayerLoot.MarkDirty`).
#[derive(Component, Debug, Default)]
pub struct ContainerDirty;

/// `Item.MarkDirty` of one of the oven's items (or the container's own).
pub fn touch(world: &mut World, e: Entity) {
    if let Some(mut c) = world.get_mut::<LootInventory>(e) {
        c.0.dirty = true;
    }
    world.entity_mut(e).insert(ContainerDirty);
}

/// port: Item.MoveToContainer into an oven (`target` -1: the oven picks; `player`: a player's
/// move, whose outputs the oven refuses). The part that did not move comes back.
#[crate::probe::hit]
pub fn move_into(world: &mut World, e: Entity, item: Item, target: i32, player: Option<u64>) -> Result<(), Item> {
    let m = item_of(&item);
    let back = with_model(world, e, |env, o| {
        env.created.insert(item.uid, item.clone());
        let r = ovens::move_to_container(env, o, m, target, player).map_err(|m| m.amount);
        // what stays outside is the caller's again
        env.created.retain(|uid, _| o.items.iter().any(|i| i.uid == *uid));
        r
    });
    match back {
        Some(Ok(())) => Ok(()),
        Some(Err(n)) => Err(Item { amount: n, ..item }),
        None => Err(item),
    }
}

/// port: BaseOven.OnItemAddedOrRemoved (added) of an item a player swapped in.
#[crate::probe::hit]
pub fn on_added(world: &mut World, e: Entity, uid: u64) {
    with_model(world, e, |env, o| {
        let Some(i) = o.item(uid) else { return };
        let it = o.items[i].clone();
        ovens::on_item_added_or_removed(env, o, &it, true);
    });
}

/// port: BaseOven.OnItemAddedOrRemoved (removed) / OnItemRemovedFromStack — a player took
/// `item` out (`whole`: the stack left; else only visual food's count restarts).
#[crate::probe::hit]
pub fn on_taken(world: &mut World, e: Entity, item: &Item, whole: bool) {
    with_model(world, e, |env, o| {
        if whole {
            ovens::on_item_added_or_removed(env, o, &item_of(item), false);
        } else if let Some(i) = o.item(item.uid) {
            let amount = o.items[i].amount;
            ovens::update_visual_food_amount(o, item.uid, amount);
        }
    });
}

/// `ItemContainer.onDirty` → `PlayerLoot.MarkDirty` of everyone looting the oven, once dirty.
pub fn mark_looters(world: &mut World, e: Entity) {
    if world.entity_mut(e).take::<ContainerDirty>().is_none() {
        return;
    }
    let looters: Vec<Entity> = world
        .query::<(Entity, &Looting)>()
        .iter(world)
        .filter(|(_, l)| l.source == Some(e))
        .map(|(p, _)| p)
        .collect();
    for p in looters {
        crate::loot::panel::mark_dirty(world, p);
    }
}
