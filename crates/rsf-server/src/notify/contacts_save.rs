//! `RelationshipManager.Save` (forDisk)'s teams and relationships, from the live ones.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, RelationshipManagerPlayerRelationships};

use super::contacts::Contacts;
use crate::entity::save::SaveInfo;

/// port: RelationshipManager.Save (forDisk) — every owner's `GetRelationshipSaveByID`, in the
/// dictionary's key order, `timeSinceSeen` at the realtime vanilla's `ToProto` read for it
/// (`contacts_clock`), else at the manager's serialization realtime (`save_clock`); the teams before them
/// (`teams::save`).
#[crate::probe::hit]
pub fn save(world: &World, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(rm) = msg.relationship_manager.as_mut() else { return };
    rm.team_list = crate::teams::save::team_list(world);
    let Some(c) = world.get_resource::<Contacts>() else { return };
    let id = msg.base_networkable.as_ref().map_or(0, |n| n.uid.0);
    let now = crate::clocks::save_clock::save_realtime(world, id, info.time).unwrap_or_else(|| crate::sim::real_time(world, crate::determinism::start::time(world)));
    let n = c.owners.values().map(|l| l.len()).sum();
    let mut reads = super::contacts_clock::save_reads(world, id, info.time, n).unwrap_or_default().into_iter();
    rm.relationships = c
        .order
        .iter()
        .map(|&owner| RelationshipManagerPlayerRelationships {
            player_id: owner,
            relations: c.owners.get(&owner).into_iter().flat_map(|l| l.iter()).map(|r| r.to_proto(reads.next().unwrap_or(now))).collect(),
        })
        .collect();
}
