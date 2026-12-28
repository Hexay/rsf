//! The accepted list from `PlayerState.missions` at EnterGame.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::protobuf as proto;
use rsf_proto::generated::unityengine::Vector3;

use super::save::alive;
use super::{FailReason, def, fail_unsaved, pm};
use crate::entity::player::Player;
use crate::notify::mission_instance_port::{MissionInstance, MissionStatus, ObjectiveStatus};
use crate::notify::mission_state;
use crate::persist::player_states;

fn vector(v: &Vector3) -> PVec3 {
    PVec3 { x: v.x, y: v.y, z: v.z }
}

/// EnterGame's missions part: a state of another save is wiped, else its missions are loaded.
pub fn on_enter_game(world: &mut World, player: Entity) {
    let Some(userid) = world.get::<Player>(player).map(|p| p.userid) else { return };
    if player_states::renew_if_stale(world, userid) {
        wipe_missions(world, player);
    } else {
        let saved = player_states::cached_missions(world, userid).cloned();
        load_missions(world, player, saved.unwrap_or_default());
        pm::missions_dirty(world, player, true);
    }
}

/// port: BasePlayer.WipeMissions — TODO(exact): the ResetPlayerState caller.
#[crate::probe::hit]
fn wipe_missions(world: &mut World, player: Entity) {
    for i in (0..pm::of(world, player).map_or(0, |m| m.accepted.len())).rev() {
        fail_unsaved(world, player, i, FailReason::ResetPlayerState);
    }
    if let Some(m) = pm::of_mut(world, player) {
        m.accepted.clear();
    }
    pm::set_active_mission_index(world, player, -1);
    pm::missions_dirty(world, player, true);
}

/// port: BasePlayer.LoadMissions — an unknown mission is dropped and no mission stays active.
#[crate::probe::hit]
fn load_missions(world: &mut World, player: Entity, loaded: proto::Missions) {
    let old = pm::of_mut(world, player).map(|m| std::mem::take(&mut m.accepted)).unwrap_or_default();
    for m in old {
        mission_state::unblock(world, m.blocker);
    }
    let mut known = !loaded.missions.is_empty();
    let mut accepted = Vec::new();
    for m in loaded.missions {
        match load_instance(world, m) {
            Some(m) => accepted.push(m),
            None => known = false,
        }
    }
    if let Some(m) = pm::of_mut(world, player) {
        m.accepted = accepted;
    }
    pm::set_active_mission_index(world, player, if known { loaded.active_mission } else { -1 });
}

fn load_instance(world: &mut World, saved: proto::MissionInstance) -> Option<MissionInstance> {
    let def = def(world, saved.mission_id)?;
    let mut m = MissionInstance::default();
    m.mission_id = saved.mission_id;
    m.status = MissionStatus::from_number(saved.mission_status);
    let Some(d) = saved.instance_data else { return Some(m) };
    m.provider_id = d.provider_id.0;
    m.start_time_utc_seconds = d.start_time_utc_seconds;
    m.end_time_utc_seconds = d.end_time_utc_seconds;
    m.has_dispensed_rewards = d.has_dispensed_rewards;
    m.mission_points = d.mission_points.iter().map(|p| (p.identifier.clone().unwrap_or_default(), vector(&p.location))).collect();
    if m.is_active() {
        m.blocker = mission_state::block(world, None, &def, &m.mission_points);
    }
    m.objective_statuses = d
        .objective_statuses
        .iter()
        .map(|s| ObjectiveStatus {
            started: s.started,
            soft_completed: s.soft_completed,
            block_reset: s.block_reset,
            completed: s.completed,
            failed: s.failed,
            progress_target: s.progress_target,
            progress_current: s.progress_current,
            world_location: vector(&s.world_location),
            ..Default::default()
        })
        .collect();
    m.spawned_mission_entities = d.mission_entities.into_iter().map(|e| (e.identifier.unwrap_or_default(), e.entity_id.0)).collect();
    m.persistent_mission_entities = d.persistent_mission_entities.iter().map(|e| e.entity_id.0).filter(|&id| alive(world, id)).collect();
    Some(m)
}
