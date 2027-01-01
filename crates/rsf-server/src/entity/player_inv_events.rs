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

/// port: PlayerInventory.OnClothingChanged — `ItemManager.EnablePooling` (on): `Invoke(DeferredServerUpdate, 0)`
/// unless pending. TODO(exact): SV_ClothingChanged (`player_clothing`) isn't run here yet; wired only for
/// an NPC's loadout (`spawn_group::loadout`), what a death drops or hands to the corpse (`combat::death::drop_active`,
/// `combat::corpse::create`), given items (`gather::give::place`), the birthday hat (`inventory::give_default_items`), the backpack a pickup displaces
/// (`loot::pickup_wear`) and what a weapon rack or mannequin takes or gives (`deployable::racks::env`), not for other item moves.
#[crate::probe::hit]
pub fn on_clothing_changed(world: &mut World, player: Entity) {
    if !super::invoke_handler::is_invoking(world, player, super::invoke_lockstep::DEFERRED_SERVER_UPDATE) {
        super::invoke_lockstep::invoke(world, player, super::invoke::Invoke::DeferredServerUpdate, 0.0);
    }
}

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

/// `CanMoveFromResponse`: success, or the error phrase (token, english) it fails with.
pub type CanMoveFromResponse = Result<(), (&'static str, &'static str)>;

/// `PlayerInventoryErrors.InvalidItem`.
const INVALID_ITEM: (&str, &str) = ("error_invaliditem", "Invalid item");
/// `PowergridFuseBox.CannotSwapFusePhrase`.
const CANNOT_SWAP_FUSE: (&str, &str) = ("fusebox.cannotswap", "A replacement fuse must be of higher condition");

/// port: PlayerInventory.CanSwapItemsFrom — an `ICanSwapFrom` entity decides (`PowergridFuseBox`, the
/// only one), else success.
#[crate::probe::hit]
pub fn can_swap_items_from(world: &World, _player: Entity, entity: Entity, displaced: &Item, incoming: &Item) -> CanMoveFromResponse {
    if super::trigger_subclass_port::prefab_is(world, entity, "PowergridFuseBox") {
        return fuse_box_can_swap_from(world, entity, displaced, incoming);
    }
    Ok(())
}

/// port: PowergridFuseBox.PlayerInventory.ICanSwapFrom.CanSwapFrom — same item only; a fuse in the box
/// is replaced only by one of higher condition.
#[crate::probe::hit]
fn fuse_box_can_swap_from(world: &World, fuse_box: Entity, displaced: &Item, incoming: &Item) -> CanMoveFromResponse {
    if displaced.itemid != incoming.itemid {
        return Err(INVALID_ITEM);
    }
    let condition = |i: &Item| i.condition.map_or(0.0, |c| c.0);
    let in_box = world.get::<crate::loot::LootInventory>(fuse_box).is_some_and(|c| c.0.find(displaced.uid).is_some());
    if in_box && condition(incoming) <= condition(displaced) {
        return Err(CANNOT_SWAP_FUSE);
    }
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
