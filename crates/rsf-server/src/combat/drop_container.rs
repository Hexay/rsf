//! `ItemContainer.Drop` into `item_drop.prefab` (`DroppedItemContainer`): what a storage
//! container held when it died with more than one item (`StorageContainer.DropItems`), and its
//! network form (`lootableCorpse` without an owner). Not yet: looting it (`RPC_OpenLoot`),
//! `RemoveMe` after `CalculateRemovalTime`, the bag's rigidbody (`EvaluateBagConditions`).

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
/// `ItemContainer.Flag.DroppedItemContainer`.
const DROPPED_ITEM_CONTAINER: i32 = 0x400;
/// `DroppedItemContainer.maxItemCount`.
const MAX_ITEM_COUNT: i32 = 36;

/// A `DroppedItemContainer` (its items are its `LootInventory`).
#[derive(Component, Debug, Clone, Copy)]
pub struct DroppedItemContainer;

/// port: ItemContainer.Drop(string,Vector3,Quaternion,float) with `destroyPercent` 0 —
/// `DroppedItemContainer.TakeFrom`: a fresh container of `maxItemCount` takes every item
/// (`MoveToContainer`), then its capacity shrinks to the item count; spawned after.
pub fn drop(world: &mut World, items: Vec<Item>, volume: i32, pos: Vec3, rot: Vec3) -> Option<Entity> {
    if items.is_empty() {
        return None;
    }
    let prefab = world.resource::<Prefabs>().id_of(ITEM_DROP)?;
    let uid = world.resource_mut::<NetIds>().take().0;
    let flags = NO_ITEM_INPUT | DROPPED_ITEM_CONTAINER;
    let mut c = ItemContainer::server_initialize(uid, MAX_ITEM_COUNT, flags, volume, Accept::Any);
    for item in items {
        crate::loot::move_to(world, &mut c, item);
    }
    c.capacity = c.items.len() as i32;
    let e = crate::entity::spawn::create_prefab(world, prefab, pos, rot, Vec3::new(1.0, 1.0, 1.0))?;
    world.entity_mut(e).insert((DroppedItemContainer, LootInventory(c)));
    crate::lifecycle::server_init(world, e);
    network::send_network_update_immediate(world, e);
    Some(e)
}

/// port: DroppedItemContainer.Save (network) — `lootableCorpse {playerName, playerID}`, unset for
/// a container's drop; the contents only go to disk.
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if world.get::<DroppedItemContainer>(e).is_some() {
        msg.lootable_corpse = Some(Box::new(ProtoLootable::default()));
    }
}
