//! `ItemContainer.Drop` into a `DroppedItemContainer`: `item_drop.prefab` with what a storage
//! container held when it died with more than one item (`StorageContainer.DropItems`), the
//! `item_drop_backpack.prefab` a player corpse leaves (`LootableCorpse.DropItems`); its network
//! form (`lootableCorpse` with the dead player's name and id, empty for a container's drop) and
//! `RemoveMe` after `CalculateRemovalTime`. Not yet: looting it (`RPC_OpenLoot`; so it is never
//! open when `RemoveMe` runs), the bag's rigidbody (`EvaluateBagConditions`), buried leftovers.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LootableCorpse as ProtoLootable};

use crate::entity::{NetIds, network};
use crate::item::container::Accept;
use crate::item::container_flags::NO_ITEM_INPUT;
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::truth::Prefabs;

const ITEM_DROP: &str = "assets/prefabs/misc/item drop/item_drop.prefab";
pub const ITEM_DROP_BACKPACK: &str = "assets/prefabs/misc/item drop/item_drop_backpack.prefab";
/// `ItemContainer.Flag.DroppedItemContainer`.
const DROPPED_ITEM_CONTAINER: i32 = 0x400;
/// `DroppedItemContainer.maxItemCount`.
const MAX_ITEM_COUNT: i32 = 36;

/// A `DroppedItemContainer` (its items are its `LootInventory`): `playerName`, `playerSteamID`.
#[derive(Component, Debug, Clone, Default)]
pub struct DroppedItemContainer {
    pub player_name: Option<String>,
    pub player_steam_id: u64,
}

/// port: ItemContainer.Drop(string,Vector3,Quaternion,float) with `destroyPercent` 0 —
/// `DroppedItemContainer.TakeFrom`: a fresh container of `maxItemCount` takes every item
/// (`MoveToContainer`), then its capacity shrinks to the item count; spawned after.
pub fn drop(world: &mut World, items: Vec<Item>, volume: i32, pos: Vec3, rot: Vec3) -> Option<Entity> {
    drop_as(world, ITEM_DROP, items, volume, (pos, rot), DroppedItemContainer::default())
}

/// `drop` into `prefab`, owned by `owner` (`LootableCorpse.DropItems` sets the dead player's).
pub fn drop_as(
    world: &mut World,
    prefab: &str,
    items: Vec<Item>,
    volume: i32,
    (pos, rot): (Vec3, Vec3),
    owner: DroppedItemContainer,
) -> Option<Entity> {
    if items.is_empty() {
        return None;
    }
    let prefab = world.resource::<Prefabs>().id_of(prefab)?;
    let uid = world.resource_mut::<NetIds>().take().0;
    let flags = NO_ITEM_INPUT | DROPPED_ITEM_CONTAINER;
    let mut c = ItemContainer::server_initialize(uid, MAX_ITEM_COUNT, flags, volume, Accept::Any);
    for item in items {
        crate::loot::move_to(world, &mut c, item);
    }
    c.capacity = c.items.len() as i32;
    let e = crate::entity::spawn::create_prefab(world, prefab, pos, rot, Vec3::new(1.0, 1.0, 1.0))?;
    world.entity_mut(e).insert((owner, LootInventory(c)));
    crate::lifecycle::server_init(world, e);
    reset_removal_time(world, e);
    network::send_network_update_immediate(world, e);
    Some(e)
}

/// `server.itemdespawn`, `itemdespawn_quick`, `itemdespawn_container_scale`.
const ITEM_DESPAWN: f32 = 300.0;
const ITEM_DESPAWN_QUICK: f32 = 30.0;
const CONTAINER_SCALE: f32 = 2.0;

/// port: DroppedItemContainer.CalculateRemovalTime — `ItemBasedDespawn` (truth entities.json:
/// item_drop on, item_drop_backpack off): the longest of its items' despawn durations, at least
/// `itemdespawn_quick`; else `itemdespawn × 16 × itemdespawn_container_scale`.
pub fn removal_time(world: &World, e: Entity) -> f32 {
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    if prefab.is_none() || prefab != world.resource::<Prefabs>().id_of(ITEM_DROP) {
        return ITEM_DESPAWN * 16.0 * CONTAINER_SCALE;
    }
    let items = world.get::<LootInventory>(e).map(|l| l.0.items.clone()).unwrap_or_default();
    items.iter().map(|i| crate::entity::world_item::despawn_duration(world, i)).fold(ITEM_DESPAWN_QUICK, f32::max)
}

/// port: DroppedItemContainer.ResetRemovalTime — `RemoveMe` (Kill: it is never open, never
/// looted) after `CalculateRemovalTime` (a replay's recorded lifetime when longer).
pub fn reset_removal_time(world: &mut World, e: Entity) {
    let nominal = removal_time(world, e);
    let after = crate::populate::pinned::despawn_after(world, e, nominal);
    crate::entity::invoke::schedule(world, e, crate::entity::invoke::Invoke::Kill, after);
}

/// port: DroppedItemContainer.Save (network) — `lootableCorpse {playerName, playerID}`; the
/// contents only go to disk.
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(d) = world.get::<DroppedItemContainer>(e) {
        msg.lootable_corpse = Some(Box::new(ProtoLootable {
            player_name: d.player_name.clone(),
            player_id: d.player_steam_id,
            ..Default::default()
        }));
    }
}
