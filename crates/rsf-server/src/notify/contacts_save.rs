//! `RelationshipManager.Save` (forDisk)'s teams and relationships, from the live ones.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, RelationshipManager, RelationshipManagerPlayerRelationships};

use super::contacts::{Contacts, RELATIONSHIP_MANAGER_PREFAB};
use crate::entity::save::SaveInfo;

/// The manager's own part of its message; a world we made ourselves has no loaded one.
pub fn record(msg: &mut ProtoEntity) -> Option<&mut RelationshipManager> {
    if msg.relationship_manager.is_none() && msg.base_networkable.as_ref()?.prefab_id == RELATIONSHIP_MANAGER_PREFAB {
        let max_team_size = super::relationship_port::max_team_size();
        msg.relationship_manager = Some(Box::new(RelationshipManager { max_team_size, ..Default::default() }));
    }
    msg.relationship_manager.as_deref_mut()
}

/// port: RelationshipManager.Save (forDisk) — every owner's `GetRelationshipSaveByID`, in the
/// dictionary's key order, `timeSinceSeen` at the realtime vanilla's `ToProto` read for it
/// (`contacts_clock`), else at the manager's serialization realtime (`save_clock`); the teams before them
/// (`teams::save`).
#[crate::probe::hit]
pub fn save(world: &World, info: SaveInfo, msg: &mut ProtoEntity) {
    let id = msg.base_networkable.as_ref().map_or(0, |n| n.uid.0);
    let Some(rm) = record(msg) else { return };
    rm.team_list = crate::teams::save::team_list(world);
    let Some(c) = world.get_resource::<Contacts>() else { return };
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
