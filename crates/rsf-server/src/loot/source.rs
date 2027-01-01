//! The container of a looted entity: its `LootInventory`, a mailbox's `InputContainer` for a looter
//! whose session shows that one, a shop front's customer side for its customer, the one of a horse's two
//! its looter opened, or the contents of a `WorldItem`'s item (a dropped backpack: `world_loot`).

use bevy_ecs::prelude::*;

use super::{CustomerInventory, LootInventory};
use super::panel::Looting;
use super::player_loot::LootRef;
use crate::base::mailbox::MailboxInput;
use crate::entity::world_item::WorldItem;
use crate::item::ItemContainer;
use crate::vehicle::horse_inventory::{HorseInventories, loot as horse};

fn shows_input(world: &World, looter: Option<Entity>, e: Entity) -> bool {
    looter.and_then(|p| world.get::<Looting>(p)).is_some_and(|l| l.containers.contains(&LootRef::Input(e)))
}

fn customer_side(world: &World, looter: Option<Entity>, e: Entity) -> bool {
    looter.is_some_and(|p| crate::deployable::display::shopfront_items::is_customer(world, e, p))
}

/// `looter` `None`: the entity's own, whoever loots it (a horse has none).
pub fn get(world: &World, looter: impl Into<Option<Entity>>, e: Entity) -> Option<&ItemContainer> {
    let looter = looter.into();
    if shows_input(world, looter, e) {
        return world.get::<MailboxInput>(e).map(|i| &i.0);
    }
    if customer_side(world, looter, e) {
        return world.get::<CustomerInventory>(e).map(|i| &i.0);
    }
    if let Some(storage) = looter.and_then(|p| horse::opened(world, p, e)) {
        return world.get::<HorseInventories>(e).map(|i| horse::held(i, storage));
    }
    let own = world.get::<LootInventory>(e).map(|i| &i.0);
    own.or_else(|| world.get::<WorldItem>(e)?.0.contents.as_deref())
}

pub fn get_mut(world: &mut World, looter: impl Into<Option<Entity>>, e: Entity) -> Option<Mut<'_, ItemContainer>> {
    let looter = looter.into();
    if shows_input(world, looter, e) {
        return world.get_mut::<MailboxInput>(e).map(|i| i.map_unchanged(|i| &mut i.0));
    }
    if customer_side(world, looter, e) {
        return world.get_mut::<CustomerInventory>(e).map(|i| i.map_unchanged(|i| &mut i.0));
    }
    if let Some(storage) = looter.and_then(|p| horse::opened(world, p, e)) {
        return world.get_mut::<HorseInventories>(e).map(|i| i.map_unchanged(|i| horse::held_mut(i, storage)));
    }
    if world.get::<LootInventory>(e).is_some() {
        return world.get_mut::<LootInventory>(e).map(|i| i.map_unchanged(|i| &mut i.0));
    }
    world.get_mut::<WorldItem>(e)?.filter_map_unchanged(|w| w.0.contents.as_deref_mut())
}

pub fn set(world: &mut World, looter: impl Into<Option<Entity>>, e: Entity, c: ItemContainer) {
    let looter = looter.into();
    if !shows_input(world, looter, e) && !customer_side(world, looter, e) && world.get::<LootInventory>(e).is_some() {
        world.entity_mut(e).insert(LootInventory(c));
    } else if let Some(mut contents) = get_mut(world, looter, e) {
        *contents = c;
    }
}

/// `ItemContainer.entityOwner` of [`get`]'s: an item's contents have none.
pub fn entity_owner(world: &World, e: Entity) -> Option<Entity> {
    (world.get::<LootInventory>(e).is_some() || horse::is_horse(world, e)).then_some(e)
}
