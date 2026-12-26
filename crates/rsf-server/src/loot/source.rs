//! The container of a looted entity: its `LootInventory`, or the contents of a `WorldItem`'s item
//! (a dropped backpack: `world_loot`).

use bevy_ecs::prelude::*;

use super::LootInventory;
use crate::entity::world_item::WorldItem;
use crate::item::ItemContainer;

pub fn get(world: &World, e: Entity) -> Option<&ItemContainer> {
    let own = world.get::<LootInventory>(e).map(|i| &i.0);
    own.or_else(|| world.get::<WorldItem>(e)?.0.contents.as_deref())
}

pub fn get_mut(world: &mut World, e: Entity) -> Option<Mut<'_, ItemContainer>> {
    if world.get::<LootInventory>(e).is_some() {
        return world.get_mut::<LootInventory>(e).map(|i| i.map_unchanged(|i| &mut i.0));
    }
    world.get_mut::<WorldItem>(e)?.filter_map_unchanged(|w| w.0.contents.as_deref_mut())
}

pub fn set(world: &mut World, e: Entity, c: ItemContainer) {
    if world.get::<LootInventory>(e).is_some() {
        world.entity_mut(e).insert(LootInventory(c));
    } else if let Some(mut contents) = get_mut(world, e) {
        *contents = c;
    }
}

/// `ItemContainer.entityOwner` of [`get`]'s: an item's contents have none.
pub fn entity_owner(world: &World, e: Entity) -> Option<Entity> {
    world.get::<LootInventory>(e).map(|_| e)
}
