//! PlayerInventory's container callbacks and backpack gates (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::inventory::PlayerInventory;
use crate::item::Item;

/// port: PlayerInventory.OnContentsDirty
#[crate::probe::hit]
pub fn on_contents_dirty(world: &mut World, player: Entity) {
    super::net_cache::invalidate(world, player);
}

/// port: PlayerInventory.DoDestroy — the three containers back to the pool: nothing to free here.
#[crate::probe::hit]
pub fn do_destroy(_world: &mut World, _player: Entity) {}

/// port: PlayerInventory.DeferredServerUpdate — `ServerUpdate(0f)`.
#[crate::probe::hit]
pub fn deferred_server_update(world: &mut World, player: Entity) {
    super::inventory::server_update(world, player);
}

/// port: PlayerInventory.CompareHostility — higher `hostileScore` first; a missing one ties.
#[crate::probe::hit]
pub fn compare_hostility(a: Option<f32>, b: Option<f32>) -> i32 {
    let (Some(a), Some(b)) = (a, b) else { return 0 };
    if a < b {
        return 1;
    }
    if a > b {
        return -1;
    }
    0
}

/// `CanMoveFromResponse`: success, or the error phrase it fails with.
pub type CanMoveFromResponse = Result<(), &'static str>;

/// port: PlayerInventory.CanSwapItemsFrom — an `ICanSwapFrom` entity decides, else success.
#[crate::probe::hit]
pub fn can_swap_items_from(_world: &World, _player: Entity, _entity: Entity, _displaced: &Item, _incoming: &Item) -> CanMoveFromResponse {
    // TODO(exact): needs ICanSwapFrom.CanSwapFrom (its implementers aren't ported).
    Ok(())
}

/// port: PlayerInventory.CanReplaceBackpack — a full backpack can't be swapped in a safe zone, nor
/// for an item that isn't lying in the world.
#[crate::probe::hit]
pub fn can_replace_backpack(world: &World, player: Entity, item_dropped_in_world: bool) -> bool {
    let Some(inv) = world.get::<PlayerInventory>(player) else { return true };
    // TODO(exact): needs ItemContainer.GetSlot (the any_backpack slot-7 lookup stands in).
    let Some(slot) = crate::item::take::any_backpack(&inv.containers) else { return true };
    if slot.contents.as_ref().is_some_and(|c| !c.items.is_empty()) {
        if super::player_flags::in_safe_zone(world, player) {
            return false;
        }
        // TODO(exact): needs Item.IsDroppedInWorld (the caller passes it).
        if !item_dropped_in_world {
            return false;
        }
    }
    true
}

/// port: PlayerInventory.DropBackpackOnDeath — outside safe zones, per `player.dropbackpackondowned`/`ondeath`.
#[crate::probe::hit]
pub fn drop_backpack_on_death(world: &mut World, player: Entity, wounded: bool) {
    if super::player_flags::in_safe_zone(world, player) {
        return;
    }
    let allowed = if wounded { crate::combat::convars::DROP_BACKPACK_ON_DOWNED } else { crate::combat::convars::DROP_BACKPACK_ON_DEATH };
    if !allowed {
        return;
    }
    let has = world.get::<PlayerInventory>(player).is_some_and(|inv| crate::item::take::any_backpack(&inv.containers).is_some());
    if has {
        // TODO(exact): needs ItemModBackpack.DropWhenDowned and PlayerInventory.TryDropBackpack.
    }
}
