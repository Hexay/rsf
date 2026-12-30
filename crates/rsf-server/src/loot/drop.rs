//! `ItemCmd`'s "drop" of an item in a looted container that is no box: a sleeper's, a corpse's, a horse's, a
//! car's, a mailbox's input, a shop front's customer side.

use bevy_ecs::prelude::*;

use super::reach::{self, Root};
use crate::entity::inventory::update_active_item;
use crate::entity::{nested_loot, world_item};
use crate::math::Vec3;

/// Whole when `amount` reaches the item's; `eyes` is `GetDropPosition`.
/// TODO(exact): a sleeper's worn item has no `OnClothingChanged` here, as in `persist::sleeper_loot::move_from`.
pub fn drop_out(world: &mut World, player: Entity, uid: u64, amount: i32, eyes: Vec3, velocity: rsf_physics::Vec3) {
    let Some(found) = reach::find(world, player, uid) else { return };
    let Root::Loot(r) = found.parent.root else { return };
    if amount < found.item.amount {
        if let Some(part) = reach::split(world, player, &found, amount) {
            world_item::drop_moving(world, part, eyes, velocity);
        }
    } else {
        let holder = r.holder();
        let parent = super::player_loot::container(world, r).and_then(|c| nested_loot::find(c, None, uid)).and_then(|(p, _)| p.cloned());
        update_if_active(world, holder, uid);
        let Some((item, slot)) = reach::take(world, player, uid) else { return };
        match &parent {
            Some(p) => world_item::drop_nested(world, item, (holder, p, slot), eyes, velocity),
            None => world_item::drop_held(world, item, (holder, slot), eyes, velocity),
        };
    }
    super::panel::mark_dirty(world, player);
}

fn update_if_active(world: &mut World, holder: Entity, uid: u64) {
    if world.get::<crate::entity::inventory::PlayerInventory>(holder).is_some_and(|i| i.active_item == uid) {
        update_active_item(world, holder, 0);
    }
}
