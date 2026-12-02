//! The network cache's item-side invalidations. Vanilla calls `InvalidateNetworkCache` from every
//! container dirty mark; ours' containers are plain data (`item::ItemContainer`) dirtied at many
//! sites without the world, so the mark is read back here: a cache filled before the entity's
//! container-holding component last changed is stale. A component mutated without a real change
//! only drops the cache early (a fresh serialization, as before caching).

use bevy_ecs::change_detection::{DetectChanges, Tick};
use bevy_ecs::prelude::*;

use crate::base::mailbox::MailboxInput;
use crate::combat::drop_container::DroppedItemContainer;
use crate::craft::crafter::ItemCrafter;
use crate::guns::magazine::Magazine;
use crate::loot::{CustomerInventory, LootInventory};
use crate::vehicle::horse_inventory::HorseInventories;
use crate::vehicle::modular_car::ModularInventory;

use super::inventory::PlayerInventory;
use super::world_item::WorldItem;

/// port: ItemContainer.MarkDirty — `entityOwner` / `playerOwner.InvalidateNetworkCache()`
/// port: StorageContainer.OnInventoryDirty — the container's own inventory
/// port: ContainerIOEntity.OnInventoryDirty
/// port: PlayerInventory.OnContentsDirty
/// port: PlayerInventory.OnItemRemoved
/// port: PlayerInventory.UpdateContainer — a dirty container's `InvalidateNetworkCache`
/// port: WorldItem.OnItemDirty
/// port: BaseProjectile.SetAmmoCount — `primaryMagazine` set, then `InvalidateNetworkCache`
/// port: ItemCrafter.ServerUpdate — `owner.InvalidateNetworkCache()` per running task
/// port: ItemCrafter.CancelTask
#[crate::probe::hit]
pub fn items_changed(world: &World, e: Entity, since: Tick) -> bool {
    let Ok(r) = world.get_entity(e) else { return false };
    let now = world.read_change_tick();
    let newer = |t: Option<Tick>| t.is_some_and(|t| t.is_newer_than(since, now));
    newer(r.get_ref::<PlayerInventory>().map(|c| c.last_changed()))
        || newer(r.get_ref::<LootInventory>().map(|c| c.last_changed()))
        || newer(r.get_ref::<CustomerInventory>().map(|c| c.last_changed()))
        || newer(r.get_ref::<MailboxInput>().map(|c| c.last_changed()))
        || newer(r.get_ref::<HorseInventories>().map(|c| c.last_changed()))
        || newer(r.get_ref::<DroppedItemContainer>().map(|c| c.last_changed()))
        || newer(r.get_ref::<ModularInventory>().map(|c| c.last_changed()))
        || newer(r.get_ref::<WorldItem>().map(|c| c.last_changed()))
        || newer(r.get_ref::<Magazine>().map(|c| c.last_changed()))
        || newer(r.get_ref::<ItemCrafter>().map(|c| c.last_changed()))
}
