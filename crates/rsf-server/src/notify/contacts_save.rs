//! `RelationshipManager.Save` (forDisk)'s relationships, from the live contacts.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, RelationshipManagerPlayerRelationships};

use super::contacts::Contacts;
use crate::entity::save::SaveInfo;

/// port: RelationshipManager.Save (forDisk) — every owner's `GetRelationshipSaveByID`, in the
/// dictionary's key order, `timeSinceSeen` at its own serialization realtime (`save_clock`). The
/// team list stays as it loaded.
pub fn save(world: &World, info: SaveInfo, msg: &mut ProtoEntity) {
    let (Some(rm), Some(c)) = (msg.relationship_manager.as_mut(), world.get_resource::<Contacts>()) else {
        return;
    };
    let id = msg.base_networkable.as_ref().map_or(0, |n| n.uid.0);
    let now = crate::clocks::save_clock::save_realtime(world, id, info.time).unwrap_or_else(|| crate::sim::real_time(world, info.time));
    rm.relationships = c
        .order
        .iter()
        .map(|&owner| RelationshipManagerPlayerRelationships {
            player_id: owner,
            relations: c.owners.get(&owner).map_or_else(Vec::new, |l| l.iter().map(|r| r.to_proto(now)).collect()),
        })
        .collect();
}
