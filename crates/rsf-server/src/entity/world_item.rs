//! Items in the world: `Item.Drop` → `DroppedItem` (`generic_world.prefab`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, WorldItem as ProtoWorldItem};

use super::groups::switch_group;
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

/// port: Item.Drop → CreateWorldObject — a DroppedItem holding `item` at `pos`. No physics
/// yet: it stays where it spawns and the drop velocity is unused (TODO rsf-physics), nor the
/// despawn timer (`DroppedItem.IdleDestroy`, TODO).
pub fn drop(world: &mut World, item: Item, pos: Vec3) -> Option<Entity> {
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
    Some(e)
}

/// port: WorldItem.Save — `worldItem.item`.
pub fn save_world_item(w: &WorldItem, msg: &mut ProtoEntity) {
    msg.world_item = Some(Box::new(ProtoWorldItem {
        item: Some(Box::new(save_item(&w.0))),
    }));
}
