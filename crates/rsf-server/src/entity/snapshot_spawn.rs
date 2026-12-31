//! An entity of a recording placed as vanilla's snapshot of it (`Restored`: networked as that
//! message), with vanilla's uid: pinned NPCs (`npc::spawn`) and unsaved live world entities
//! (`populate::pin_live`). No `ServerInit` runs: its state is the recorded one.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::groups::Groups;
use super::saved::Restored;
use super::{NetId, NetIds, NetIndex, Networkable, Transform};
use crate::math::Vec3;

/// [`spawn`] of an unsaved entity, with its prefab's colliders and triggers.
pub fn spawn_solid(world: &mut World, uid: u64, prefab: u32, msg: ProtoEntity, parent: Option<Entity>) -> Entity {
    let e = spawn(world, uid, prefab, msg, parent, true);
    super::colliders::add_colliders(world, e);
    e
}

/// A root (`parent` None: the snapshot's group) or a child (its parent's group, local pose);
/// `unsaved`: kept off the save list (`Unsaved` must be in the spawn bundle).
pub fn spawn(world: &mut World, uid: u64, prefab: u32, mut msg: ProtoEntity, parent: Option<Entity>, unsaved: bool) -> Entity {
    let id = NetId(uid);
    {
        let mut ids = world.resource_mut::<NetIds>();
        ids.register(id);
        crate::persist::load::register_uids(&mut ids, &msg);
    }
    let b = msg.base_entity.as_deref().cloned().unwrap_or_default();
    let tf = Transform { position: Vec3::from_proto(&b.pos), rotation: Vec3::from_proto(&b.rot) };
    let group = match parent {
        Some(p) => world.get::<Networkable>(p).and_then(|n| n.group),
        None => msg.base_networkable.as_deref().map(|n| n.group),
    };
    msg.created_this_frame = false;
    let net = Networkable { id, prefab_id: prefab, group, creation_frame: 0 };
    let e = if unsaved {
        world.spawn((net, tf, Restored(msg), crate::persist::save_list::Unsaved)).id()
    } else {
        world.spawn((net, tf, Restored(msg))).id()
    };
    world.resource_mut::<NetIndex>().0.insert(id, e);
    if let Some(g) = group {
        world.resource_mut::<Groups>().join(g, id);
    }
    e
}
