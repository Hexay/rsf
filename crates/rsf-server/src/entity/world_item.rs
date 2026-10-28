//! Items in the world: `Item.Drop` → `DroppedItem` (`generic_world.prefab`).

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    Entity as ProtoEntity, UpdateItem, WorldItem as ProtoWorldItem,
};

use super::groups::switch_group;
use super::rpc::rpc_to_group;
use super::invoke::{Invoke, schedule};
use crate::truth::StringPool;
use super::visibility::{NetworkRange, VisibilityGrid};
use super::{NetIds, NetIndex, Networkable, Transform};
use crate::item::Item;
use crate::item::save::save_item;
use crate::math::Vec3;
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::world::WorldInfo;

pub const GENERIC_WORLD_PREFAB: &str = "assets/prefabs/misc/burlap sack/generic_world.prefab";

/// `WorldItem.item`.
#[derive(Component, Debug, Clone)]
pub struct WorldItem(pub Item);

/// `Item.Drop` at rest: falls from `pos` (`item_physics`).
pub fn drop(world: &mut World, item: Item, pos: Vec3) -> Option<Entity> {
    drop_moving(world, item, pos, rsf_physics::Vec3::ZERO)
}

/// `server.itemdespawn`, `itemdespawn_quick`, `itemdespawn_container_max_multiplier`.
const ITEM_DESPAWN: f32 = 300.0;
const ITEM_DESPAWN_QUICK: f32 = 30.0;
const CONTAINER_MAX_MULTIPLIER: i32 = 24;

/// port: Item.GetDespawnDuration
pub fn despawn_duration(world: &World, item: &Item) -> f32 {
    let defs = world.resource::<crate::truth::ItemDefinitions>();
    let mult = |i: &Item| defs.get(i.itemid).map_or(1, |d| d.despawn_multiplier.max(1));
    if defs.get(item.itemid).is_some_and(|d| d.quick_despawn) {
        return ITEM_DESPAWN_QUICK;
    }
    let contents: i32 = item.contents.iter().flat_map(|c| c.items.iter()).map(mult).sum();
    mult(item).max(contents).min(CONTAINER_MAX_MULTIPLIER) as f32 * ITEM_DESPAWN
}

/// port: DroppedItem.ServerInit's `Invoke(IdleDestroy, GetDespawnDuration())`.
pub fn start_despawn(world: &mut World, e: Entity) {
    let Some(d) = world.get::<WorldItem>(e).map(|w| despawn_duration(world, &w.0)) else {
        return;
    };
    let after = crate::populate::pinned::despawn_after(world, e, d);
    schedule(world, e, Invoke::IdleDestroy, after);
}

/// port: DroppedItem.IdleDestroy — `DestroyItem` (its held entity goes: ItemModEntity.OnRemove),
/// then `Kill`. No buried-items registry.
pub fn idle_destroy(world: &mut World, e: Entity) {
    let held = world.get::<WorldItem>(e).map_or(0, |w| w.0.held_entity);
    if let Some(&h) = world.resource::<NetIndex>().0.get(&super::NetId(held)) {
        super::kill::kill(world, h);
    }
    super::kill::kill(world, e);
}

/// port: Item.Drop → CreateWorldObject + SetVelocity — a DroppedItem holding `item` at `pos`,
/// falling with `velocity` (`item_physics`).
pub fn drop_moving(
    world: &mut World,
    item: Item,
    pos: Vec3,
    velocity: rsf_physics::Vec3,
) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(GENERIC_WORLD_PREFAB)?;
    let id = world.resource_mut::<NetIds>().take();
    let net = Networkable {
        id,
        prefab_id: prefab,
        group: None,
        creation_frame: world.resource::<SimTime>().frame,
    };
    let tf = Transform {
        position: pos,
        rotation: Vec3::ZERO,
    };
    let e = world.spawn((net, tf, WorldItem(item))).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    let terrain = world.resource::<WorldInfo>().height.height(pos.x, pos.z);
    let group = world
        .resource::<VisibilityGrid>()
        .group_id(pos, terrain, NetworkRange::Medium);
    switch_group(world, e, group);
    // WorldItem.InitializeItem → OnItemDirty → DoItemNetworking.
    schedule(world, e, Invoke::SendItemUpdate, 0.1);
    start_despawn(world, e);
    crate::item_physics::launch(world, e, velocity);
    Some(e)
}

/// port: ItemPickup.Spawn — a spawned (not loaded) pickup creates its item (`itemDef`, `amount`,
/// `skinOverride`) and `InitializeItem`s it. `GetDespawnDuration` is infinite: no IdleDestroy.
pub fn spawn_pickup(world: &mut World, e: Entity) {
    if world.contains_resource::<crate::stability::LoadingSave>() || world.get::<WorldItem>(e).is_some() {
        return;
    }
    let Some(f) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.item_pickup.clone())
    else {
        return;
    };
    let Some(id) = world.resource::<crate::truth::ItemDefinitions>().by_name(&f.item).map(|d| d.itemid) else {
        return;
    };
    let Some(mut item) = crate::item_create::create(world, id, f.amount) else {
        return;
    };
    item.skin = f.skin;
    // Spawn's snapshot went out itemless; vanilla's next network tick carries one with the item.
    world.entity_mut(e).insert((WorldItem(item), super::NetworkDirty));
    // At startup the update can reach no one; our first frames run only once a player joins.
    if world.query::<&super::player::Player>().iter(world).any(|p| p.owner.is_some()) {
        schedule(world, e, Invoke::SendItemUpdate, 0.1);
    }
}

/// `Item.Save` of a world item: `worldEntity` is its WorldItem (`Item.SetWorldEntity`).
fn saved(world: &World, e: Entity) -> Option<rsf_proto::generated::protobuf::Item> {
    let mut item = save_item(&world.get::<WorldItem>(e)?.0);
    item.world_entity = NetworkableId(world.get::<Networkable>(e)?.id.0);
    Some(item)
}

/// port: WorldItem.SendItemUpdate — ClientRPC `UpdateItem` {item} to the network group.
pub fn send_item_update(world: &mut World, e: Entity) {
    let Some(item) = saved(world, e) else {
        return;
    };
    let msg = UpdateItem {
        item: Some(Box::new(item)),
    };
    let name = world.resource::<StringPool>().get("UpdateItem");
    rpc_to_group(world, e, name, msg.to_bytes().unwrap_or_default());
}

/// port: WorldItem.Save — `worldItem.item`.
pub fn save_world_item(world: &World, e: Entity, msg: &mut ProtoEntity) {
    msg.world_item = saved(world, e).map(|item| {
        Box::new(ProtoWorldItem {
            item: Some(Box::new(item)),
        })
    });
}
