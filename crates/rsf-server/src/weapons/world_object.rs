//! What weapons put into the world beyond `world_item::drop`: `Item.CreateWorldObject` with a
//! rotation and an optional parent (an arrow stuck in a wall or a player), entity flags of
//! weapon-made entities, and their network form (`BaseEntity.Save`: parent + local pose).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, ParentInfo};
use rsf_net::DestroyMode;

use crate::building::geom::{euler_angles, look_rotation};
use crate::entity::groups::switch_group;
use crate::entity::visibility::{NetworkRange, VisibilityGrid};
use crate::entity::world_item::{GENERIC_WORLD_PREFAB, WorldItem};
use crate::entity::{NetIds, NetIndex, NetId, Networkable, Transform, kill};
use crate::item::Item;
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::world::WorldInfo;

/// `BaseEntity.parentEntity` / `parentBone` of a weapon-made entity, with its pose local to the
/// parent (the network form). `Transform` keeps the world pose.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
#[component(
    on_insert = crate::children::kids::on_insert::<Parented>,
    on_discard = crate::children::kids::on_discard::<Parented>,
    on_remove = crate::children::links::on_unlink::<Parented>
)]
pub struct Parented {
    pub parent: Entity,
    pub bone: u32,
    pub local_pos: PVec3,
    pub local_rot: Quat,
}

/// `BaseEntity.flags` of a weapon-made entity (thrown explosives, stuck world items).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EntityFlags(pub i32);

/// `BaseEntity.Flags`.
pub use crate::base::flags;

/// `Quaternion.LookRotation(dir)` as the Euler degrees `Transform` stores.
pub fn look_euler(dir: PVec3) -> PVec3 {
    euler_angles(look_rotation(dir, PVec3::UP))
}

/// Euler degrees of a quaternion.
pub fn euler_of(q: Quat) -> PVec3 {
    euler_angles(q)
}

/// port: Item.CreateWorldObject — a `generic_world` DroppedItem holding `item` with the world
/// pose `pos`/`rot` (Euler degrees); parented, it joins the parent's network group. Callers
/// give a loose one its rigidbody (`item_physics::launch`).
#[crate::probe::hit]
pub fn create_world_object(
    world: &mut World,
    item: Item,
    pos: PVec3,
    rot: PVec3,
    parent: Option<Parented>,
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
        position: pos.into(),
        rotation: rot.into(),
    };
    let e = world.spawn((net, tf, WorldItem::created(item))).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    // WorldItem.InitializeItem's NpcFoodManager.Add, before Spawn
    crate::animal::brain::food::server_init(world, e);
    crate::entity::world_item::initialize_invokes(world, e);
    let group = match parent.and_then(|p| world.get::<Networkable>(p.parent)?.group) {
        Some(g) => g,
        None => {
            let terrain = world.resource::<WorldInfo>().height.height(pos.x, pos.z);
            let range = world
                .resource::<Prefabs>()
                .get(prefab)
                .map_or(NetworkRange::Medium, crate::entity::spawn::network_range);
            world
                .resource::<VisibilityGrid>()
                .group_id(pos.into(), terrain, range)
        }
    };
    if let Some(p) = parent {
        world.entity_mut(e).insert(p);
        crate::item_physics::parented::on_parented(world, e);
    }
    switch_group(world, e, group);
    // Spawn's SendNetworkUpdateImmediate.
    crate::entity::network::send_network_update_immediate(world, e);
    crate::entity::world_item::set_world_entity(world, e);
    Some(e)
}

/// `CreateWorldObject(...).Kill(DestroyMode.Gib)`: the item breaks where it landed (its held
/// entity goes with it: ItemModEntity.OnRemove).
pub fn create_and_gib(world: &mut World, item: Item, pos: PVec3, rot: PVec3) {
    let held = item.held_entity;
    if let Some(e) = create_world_object(world, item, pos, rot, None) {
        kill::kill_mode(world, e, DestroyMode::GIB);
    }
    if let Some(&h) = world.resource::<NetIndex>().0.get(&NetId(held)) {
        kill::kill(world, h);
    }
}

/// The flags, parent and local pose of a weapon-made entity's `BaseEntity.Save`.
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let (Some(f), Some(b)) = (world.get::<EntityFlags>(e), msg.base_entity.as_mut()) {
        b.flags = f.0;
    }
    let Some(p) = world.get::<Parented>(e) else {
        return;
    };
    let Some(uid) = world.get::<Networkable>(p.parent).map(|n| n.id.0) else {
        return;
    };
    msg.parent = Some(Box::new(ParentInfo {
        uid: NetworkableId(uid),
        bone: p.bone,
    }));
    if let Some(b) = msg.base_entity.as_mut() {
        let r = euler_of(p.local_rot);
        b.pos = crate::math::Vec3::from(p.local_pos).proto();
        b.rot = crate::math::Vec3::from(r).proto();
    }
}
