//! `PlayerState.missions` from the accepted list.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf as proto;
use rsf_proto::generated::unityengine::Vector3;

use super::pm;
use crate::notify::mission_instance_port::{MissionInstance, MissionStatus};

fn vector(v: PVec3) -> Vector3 {
    Vector3 { x: v.x, y: v.y, z: v.z }
}

pub(super) fn alive(world: &World, id: u64) -> bool {
    world.resource::<crate::entity::NetIndex>().0.contains_key(&crate::entity::NetId(id))
}

fn instance_data(world: &World, m: &MissionInstance) -> proto::MissionInstanceData {
    proto::MissionInstanceData {
        // vanilla never sets it
        player_input_required: 0,
        provider_id: NetworkableId(m.provider_id),
        start_time_utc_seconds: m.start_time_utc_seconds,
        end_time_utc_seconds: m.end_time_utc_seconds,
        has_dispensed_rewards: m.has_dispensed_rewards,
        mission_points: m.mission_points.iter().map(|(k, p)| proto::MissionPoint { identifier: Some(k.clone()), location: vector(*p) }).collect(),
        objective_statuses: m
            .objective_statuses
            .iter()
            .map(|s| proto::ObjectiveStatus {
                soft_completed: s.soft_completed,
                block_reset: s.block_reset,
                completed: s.completed,
                failed: s.failed,
                started: s.started,
                progress_current: s.progress_current,
                progress_target: s.progress_target,
                world_location: vector(s.world_location),
            })
            .collect(),
        mission_entities: m
            .spawned_mission_entities
            .iter()
            .filter(|(_, id)| alive(world, *id))
            .map(|(k, id)| proto::MissionEntity { identifier: Some(k.clone()), entity_id: NetworkableId(*id) })
            .collect(),
        persistent_mission_entities: m
            .persistent_mission_entities
            .iter()
            .filter(|&&id| alive(world, id))
            .map(|&id| proto::PersistentMissionEntityData { entity_id: NetworkableId(id) })
            .collect(),
    }
}

/// port: BasePlayer.UpdatePlayerStateMissionsData — instances of an unknown mission or without a status are skipped,
/// TODO(exact): and move the active index.
#[crate::probe::hit]
pub fn player_state_missions(world: &World, player: Entity) -> proto::Missions {
    let Some(m) = pm::of(world, player) else { return proto::Missions::default() };
    let valid = |a: &&MissionInstance| !matches!(a.status, MissionStatus::Undefined | MissionStatus::Pending) && super::def(world, a.mission_id).is_some();
    proto::Missions {
        missions: m
            .accepted
            .iter()
            .filter(valid)
            .map(|a| proto::MissionInstance {
                mission_id: a.mission_id,
                mission_status: a.status as u32,
                instance_data: Some(Box::new(instance_data(world, a))),
            })
            .collect(),
        active_mission: m.active_index,
    }
}
