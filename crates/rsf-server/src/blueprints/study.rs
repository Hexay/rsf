//! `ItemModStudyBlueprint`: the blueprint item's "study" action.

use bevy_ecs::prelude::*;

use super::player::{is_unlocked, unlock};
use crate::building::pay::use_items;
use crate::deployable::ctx;
use crate::entity::inventory::PlayerInventory;
use crate::item::{Item, bp_target};
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::loot::player_loot::{LootRef, container};
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprints;

pub const COMMAND: &str = "study";
const STUDY_EFFECT: &str = "assets/prefabs/misc/blueprintbase/effects/blueprint_read.prefab";

/// Where the player may study an item: their own (a worn backpack's contents too), or in a looted container.
#[derive(Clone, Copy)]
enum At {
    Own,
    Nested,
    Loot(LootRef),
}

fn locate(world: &World, player: Entity, uid: u64) -> Option<(At, Item)> {
    let own = &world.get::<PlayerInventory>(player)?.containers;
    if let Some(i) = own.item(uid) {
        return Some((At::Own, i.clone()));
    }
    if let Some(i) = crate::loot::nested::item(own, uid) {
        return Some((At::Nested, i.clone()));
    }
    let looted = world.get::<Looting>(player)?.containers.iter();
    looted.copied().find_map(|c| {
        let held = container(world, c)?;
        held.items.iter().find(|i| i.uid == uid).map(|i| (At::Loot(c), i.clone()))
    })
}

/// `PlayerInventory.ItemCmd`'s `FindItemByUID` for an item that is no top one of the player's:
/// there, and neither it nor its container locked.
pub fn reachable(world: &World, player: Entity, uid: u64) -> bool {
    let locked = |c: LootRef| container(world, c).is_some_and(|c| c.is_locked());
    locate(world, player, uid).is_some_and(|(at, item)| {
        !item.has_flag(crate::item::item_flags::IS_LOCKED) && !matches!(at, At::Loot(c) if locked(c))
    })
}

/// `SplitItem(1)` and `UseItem()`, or `UseItem()` alone: one less, and a split takes a uid.
fn use_one(world: &mut World, player: Entity, at: At, item: &Item) {
    if item.amount > 1 {
        world.resource_mut::<crate::entity::NetIds>().take();
    }
    let shrink = |c: &mut crate::item::ItemContainer| {
        if let Some(i) = c.find(item.uid) {
            c.items[i].amount -= 1;
            if c.items[i].amount <= 0 {
                c.remove(item.uid);
            }
            c.dirty = true;
        }
    };
    match at {
        At::Own => use_items(world, player, item.uid, 1),
        At::Nested => {
            if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
                for top in &mut inv.containers.0 {
                    if let Some(c) = crate::loot::nested::holder_mut(top, item.uid) {
                        shrink(c);
                        top.dirty = true;
                        break;
                    }
                }
            }
        }
        At::Loot(LootRef::Inventory(e)) => {
            if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
                shrink(&mut inv.0);
            }
            crate::deployable::farm::bench::loot_dirty(world, e);
        }
        At::Loot(_) => {}
    }
}

/// port: ItemModStudyBlueprint.ServerCommand — nothing when the target and its additional unlocks are
/// known already or it is a default blueprint. TODO(exact): an item in a looted player, corpse, horse
/// or modular car (`LootRef` other than `Inventory`) is refused; vanilla lets it be studied there.
#[crate::probe::hit]
pub fn server_command(world: &mut World, player: Entity, item: u64) {
    let Some((at, item)) = locate(world, player, item) else { return };
    let target = bp_target(&item);
    let base = world.resource::<ItemDefinitions>().get(item.itemid).is_some_and(|d| d.shortname == "blueprintbase");
    if !base || target == 0 || matches!(at, At::Loot(c) if !matches!(c, LootRef::Inventory(_))) {
        return;
    }
    if is_blueprint_unlocked(world, player, target) {
        return;
    }
    use_one(world, player, at, &item);
    unlock(world, player, target);
    for more in additional_unlocks(world, target) {
        unlock(world, player, more);
    }
    let (bone, zero) = (ctx::pooled(world, "head"), rsf_physics::Vec3::ZERO);
    crate::combat::effects::run_on(world, STUDY_EFFECT, player, bone, zero, zero, 0, 0);
}

fn additional_unlocks(world: &World, target: i32) -> Vec<i32> {
    world.resource::<Blueprints>().learn(target).map(|l| l.additional_unlocks.clone()).unwrap_or_default()
}

/// port: ItemModStudyBlueprint.IsBlueprintUnlocked(ItemDefinition,BasePlayer)
#[crate::probe::hit]
fn is_blueprint_unlocked(world: &mut World, player: Entity, target: i32) -> bool {
    let more = additional_unlocks(world, target);
    let known = is_unlocked(world, player, target) && more.iter().all(|&id| is_unlocked(world, player, id));
    known || world.resource::<Blueprints>().learn(target).is_some_and(|l| l.default_blueprint)
}
