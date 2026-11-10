//! `RelationshipManager.Save` (forDisk)'s relationships, from the live contacts.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, RelationshipManagerPlayerRelationships};

use super::contacts::Contacts;
use crate::entity::save::SaveInfo;

/// port: RelationshipManager.Save (forDisk) — every owner's `GetRelationshipSaveByID`, in the
/// dictionary's key order, `timeSinceSeen` at the realtime vanilla's `ToProto` read for it
/// (`contacts_clock`), else at the manager's serialization realtime (`save_clock`). The team list
/// stays as it loaded.
pub fn save(world: &World, info: SaveInfo, msg: &mut ProtoEntity) {
    let (Some(rm), Some(c)) = (msg.relationship_manager.as_mut(), world.get_resource::<Contacts>()) else {
        return;
    };
    let id = msg.base_networkable.as_ref().map_or(0, |n| n.uid.0);
    let now = crate::clocks::save_clock::save_realtime(world, id, info.time).unwrap_or_else(|| crate::sim::real_time(world, info.time));
    let lists = || c.order.iter().map(|o| c.owners.get(o).map_or(&[][..], Vec::as_slice));
    let n = lists().map(<[_]>::len).sum();
    let mut reads = super::contacts_clock::save_reads(world, id, info.time, n).unwrap_or_default().into_iter();
    rm.relationships = c
        .order
        .iter()
        .zip(lists())
        .map(|(&owner, l)| RelationshipManagerPlayerRelationships {
            player_id: owner,
            relations: l.iter().map(|r| r.to_proto(reads.next().unwrap_or(now))).collect(),
        })
        .collect();
}
