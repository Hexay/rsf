//! A player's parent through the disk save: `BaseEntity.Save`'s `forDisk` branch for a `BasePlayer`, and
//! `BaseEntity.Load`'s `SetParent` once every record of a save is an entity.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, ParentInfo};
use rsf_unity::unity::transform::{local, store, world_rotation};

use super::{Parent, frame, to_world};
use crate::entity::networkable_port::NetChildren;
use crate::entity::player::{PLAYER_PREFAB, Player};
use crate::entity::{NetId, NetIndex, NetworkDirty, Transform};
use crate::math::Vec3;
use crate::math::unity::{euler, euler_angles};
use crate::vehicle::mount::rider_pose;

/// port: BaseEntity.Save (forDisk, a BasePlayer): `localPosition`, `localRotation` and `ParentInfo`; under a parent with
/// `enableSaving` off the world pose and no parent. The rotation is the body's, not the view angles.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, p: &Player, msg: &mut ProtoEntity) {
    let own = rider_pose::local_rotation(world, e)
        .or_else(|| p.parent.map(|par| euler_angles(par.turn).into()))
        .or_else(|| p.turned.map(|q| euler_angles(q).into()))
        .unwrap_or_else(|| Vec3::new(0.0, p.transform_yaw, 0.0));
    let parent = p.parent.map(|par| (par.entity, par.uid, Vec3::from(par.local))).or_else(|| {
        let (uid, at) = rider_pose::network_parent(world, e)?;
        Some((*world.resource::<NetIndex>().0.get(&NetId(uid))?, uid, at))
    });
    let saved = parent.filter(|&(host, ..)| crate::persist::held_saving::saves(world, host));
    if let Some(b) = msg.base_entity.as_mut() {
        b.rot = match (parent, saved) {
            (Some((host, ..)), None) => world_angles(world, host, own),
            _ => own,
        }
        .proto();
        if let Some((_, _, at)) = saved {
            b.pos = at.proto();
        }
    }
    msg.parent = saved.map(|(_, uid, _)| Box::new(ParentInfo { uid: NetworkableId(uid), bone: 0 }));
}

fn world_angles(world: &World, host: Entity, own: Vec3) -> Vec3 {
    let (at, q) = frame(world, host);
    euler_angles(world_rotation(&[local(at, q), local(PVec3::ZERO, euler(own.into()))])).into()
}

/// The parents of the players among `records` (a save's, in file order), once all of them are entities.
/// `live`: a running server's snapshot, whose riders `vehicle::mount::restore_rider` seats.
pub fn load_all<'a>(world: &mut World, records: impl Iterator<Item = &'a ProtoEntity> + Clone, live: bool) {
    if !records.clone().any(|r| is_player(r) && r.parent.is_some()) {
        return;
    }
    let index = &world.resource::<NetIndex>().0;
    let entity = |r: &ProtoEntity| index.get(&NetId(r.base_networkable.as_deref()?.uid.0)).copied();
    let loaded: Vec<(&ProtoEntity, Entity)> = records.filter_map(|r| Some((r, entity(r)?))).collect();
    let order: HashMap<Entity, usize> = loaded.iter().enumerate().map(|(i, r)| (r.1, i)).collect();
    for (i, &(rec, e)) in loaded.iter().enumerate().filter(|(_, r)| is_player(r.0)) {
        let Some(host) = load(world, e, rec, live) else { continue };
        // AddChild ran in file order
        if let Some(mut kids) = world.get_mut::<NetChildren>(host) {
            kids.0.retain(|&c| c != e);
            let at = kids.0.iter().position(|c| order.get(c).is_some_and(|&j| j > i)).unwrap_or(kids.0.len());
            kids.0.insert(at, e);
        }
    }
}

pub fn is_player(rec: &ProtoEntity) -> bool {
    rec.base_player.is_some() && rec.base_networkable.as_deref().is_some_and(|b| b.prefab_id == PLAYER_PREFAB)
}

/// port: BaseEntity.Load (fromDisk, a BasePlayer): the local pose, then `SetParent(Find(parent.uid), bone)` without
/// `worldPositionStays`: a parent that is gone leaves the local numbers as the world pose. The parent, if set.
/// TODO(exact): `parent.bone`; `TransformState` turns the eyes by the parent's final rotation, not by the one it has
/// before its own later Load; BasePlayer.HandleMountedOnLoad (a sleeper is put off its seat).
#[crate::probe::hit]
fn load(world: &mut World, e: Entity, rec: &ProtoEntity, live: bool) -> Option<Entity> {
    let uid = rec.parent.as_deref()?.uid.0;
    if live && rec.base_player.as_deref().is_some_and(|b| b.mounted.0 == uid) {
        return None;
    }
    let pose = rec.base_entity.as_deref()?;
    let (at, rot) = (PVec3::from(Vec3::from_proto(&pose.pos)), Vec3::from_proto(&pose.rot));
    let turn = store(euler(rot.into()));
    let host = world.resource::<NetIndex>().0.get(&NetId(uid)).copied();
    if host.is_some_and(|h| crate::entity::hierarchy_port::has_child(world, e, h)) {
        return None;
    }
    let Some(entity) = host else {
        if !live {
            world.get_mut::<Player>(e)?.turned = Some(turn);
        }
        return None;
    };
    crate::entity::body_facing::transform_state(world, e, None, Some(entity));
    let pos: Vec3 = to_world(world, entity, at).into();
    world.get_mut::<Transform>(e)?.position = pos;
    let mut p = world.get_mut::<Player>(e)?;
    p.parent = Some(Parent { entity, uid, local: at, turn });
    p.grid_cell = Some(crate::entity::player_grid::cell(pos));
    crate::children::links::relink(world, e, None, Some(entity));
    Some(entity)
}

/// port: BasePlayer.EndSleeping's `HasParent` part: `SetParent(null, worldPositionStays: true)`, `RemoveFromTriggers`,
/// `ForceUpdateTriggers`, so only a trigger it still stands in carries it on. The parenting triggers only.
#[crate::probe::hit]
pub fn on_end_sleeping(world: &mut World, e: Entity) {
    if !super::change_parent(world, e, None) {
        return;
    }
    crate::entity::player::update_network_group(world, e);
    world.entity_mut(e).insert(NetworkDirty);
    super::trigger::remove_from_triggers(world, e);
    super::trigger::force_update(world, e, true, true);
}
