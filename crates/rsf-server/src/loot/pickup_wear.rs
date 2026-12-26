//! A picked-up backpack takes the worn one's slot: `PlayerInventory.WearItemCheck` moves the worn one out first.

use bevy_ecs::prelude::*;

use crate::entity::inventory::PlayerInventory;
use crate::entity::player_inv_events::on_clothing_changed;
use crate::entity::{bounds, held_parent, player_flags, world_item};
use crate::item::Item;
use crate::item::container::BACKPACK_SLOT;
use crate::item::gate::Gate;
use crate::item::moves::{BELT, MAIN, MoveOpts, Moving, WEAR};
use crate::truth::ItemDefinitions;
use crate::truth::items::def_flags;

/// The worn item that `item`, dropped in the world, replaces: GetIdealPickupContainer picks the wear
/// container and CanReplaceBackpack holds (a filled one stays in a safe zone).
fn replaced(world: &World, player: Entity, item: &Item) -> Option<Item> {
    let defs = world.resource::<ItemDefinitions>();
    let containers = &world.get::<PlayerInventory>(player)?.containers;
    if !defs.get(item.itemid)?.has_flag(def_flags::BACKPACK) || containers.ideal_pickup_container(defs, item, true, &mut Gate::open()) != Some(WEAR) {
        return None;
    }
    let wear = &containers.0[WEAR];
    let worn = &wear.items[wear.slot(BACKPACK_SLOT)?];
    let filled = worn.contents.as_ref().is_some_and(|c| !c.items.is_empty());
    (!filled || !player_flags::in_safe_zone(world, player)).then(|| worn.clone())
}

/// WearItemCheck's displaced clothing for the backpack slot: to main, else the belt, else dropped.
/// TODO(exact): a CanWearItem plugin's refusal comes before it; other clothing by `occupationOver/Under`.
pub fn displace_worn_backpack(world: &mut World, player: Entity, item: &Item) {
    let Some(worn) = replaced(world, player, item) else { return };
    let moved = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        world.get_mut::<PlayerInventory>(player).is_some_and(|mut inv| {
            [MAIN, BELT].into_iter().any(|to| {
                let from = Moving::In { container: WEAR, uid: worn.uid };
                inv.containers.move_to_container_gated(&defs, from, to, -1, MoveOpts::default(), &mut Gate::open()).unwrap_or(false)
            })
        })
    });
    if moved {
        held_parent::moved_within_player(world, player, worn.uid);
        on_clothing_changed(world, player);
        return;
    }
    let eyes = bounds::eyes_position(world, player).into();
    let velocity = crate::item_physics::velocity::player_drop(world, player);
    let Some(worn) = world.get_mut::<PlayerInventory>(player).and_then(|mut inv| inv.containers.0[WEAR].remove(worn.uid)) else { return };
    world_item::drop_held(world, worn, (player, BACKPACK_SLOT), eyes, velocity);
    // Drop's RemoveFromContainer, after the world item's own invokes
    on_clothing_changed(world, player);
}
