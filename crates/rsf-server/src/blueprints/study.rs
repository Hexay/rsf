//! `ItemModStudyBlueprint`: the blueprint item's "study" action.

use bevy_ecs::prelude::*;

use super::player::{is_unlocked, unlock};
use crate::deployable::ctx;
use crate::item::{Item, bp_target};
use crate::loot::reach;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprints;

pub const COMMAND: &str = "study";
const STUDY_EFFECT: &str = "assets/prefabs/misc/blueprintbase/effects/blueprint_read.prefab";

/// `SplitItem(1)` and `UseItem()`, or `UseItem()` alone: one less, and a split takes a uid.
fn use_one(world: &mut World, player: Entity, item: &Item) {
    if item.amount > 1 {
        world.resource_mut::<crate::entity::NetIds>().take();
    }
    reach::use_items(world, player, item.uid, 1);
}

/// port: ItemModStudyBlueprint.ServerCommand — nothing when the target and its additional unlocks are
/// known already or it is a default blueprint.
#[crate::probe::hit]
pub fn server_command(world: &mut World, player: Entity, item: u64) {
    let Some(item) = reach::item(world, player, item) else { return };
    let target = bp_target(&item);
    let base = world.resource::<ItemDefinitions>().get(item.itemid).is_some_and(|d| d.shortname == "blueprintbase");
    if !base || target == 0 {
        return;
    }
    if is_blueprint_unlocked(world, player, target) {
        return;
    }
    use_one(world, player, &item);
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
