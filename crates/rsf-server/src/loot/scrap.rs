//! LootContainer.GenerateScrap and the drop of what finds no room.

use bevy_ecs::prelude::*;

use super::{create, place};
use crate::entity::world_item;
use crate::item::{Item, ItemContainer};
use crate::truth::loot::LootTable;

/// port: LootContainer.GenerateScrap — `scrapAmount` into the container; the rest is returned
/// for [`drop_overflow`].
#[crate::probe::hit(vector = super::refresh_vector::generate_scrap)]
pub(super) fn generate_scrap(world: &mut World, t: &LootTable, c: &mut ItemContainer) -> Option<Item> {
    if t.scrap_amount <= 0 {
        return None;
    }
    let item = create(world, "scrap", t.scrap_amount)?;
    place::move_or_rest(world, None, c, item)
}

/// GenerateScrap's `item.Drop(transform.position, GetInheritedDropVelocity())` for `e`'s scrap
/// that did not fit. TODO: the inherited velocity of a moving parent (static containers: zero).
pub(crate) fn drop_overflow(world: &mut World, e: Entity, rest: Option<Item>) {
    let Some(item) = rest else { return };
    let (pos, _) = crate::entity::bounds::world_frame(world, e);
    world_item::drop(world, item, pos.into());
}
