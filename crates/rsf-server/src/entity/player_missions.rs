//! BasePlayer's accepted missions, a field of `Player`: the list and the active index.
//! `PlayerState.missions` is `persist::player_states`', the mission's own logic `crate::missions`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::player::Player;
use crate::notify::mission_instance_port::{MissionInstance, MissionStatus};
use crate::truth::missions::{MissionData, MissionDef};

/// `BaseMission.MissionEventType`, those with a caller or a listener in ours.
pub mod event {
    pub const HARVEST: i32 = 1;
    pub const CONVERSATION: i32 = 2;
    pub const KILL_ENTITY: i32 = 3;
    pub const ACQUIRE_ITEM: i32 = 4;
    pub const FREE_CRATE: i32 = 5;
    pub const ACQUIRE_ITEM_STACK: i32 = 15;
    pub const OPEN_STORAGE: i32 = 16;
    pub const PLAY_BOOMBOX: i32 = 23;
}

/// `BaseMission.MissionEventPayload`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissionEventPayload {
    pub uint_identifier: u32,
    pub int_identifier: i32,
    pub network_identifier: u64,
    pub string_identifier: Option<String>,
    pub world_position: PVec3,
}

/// `acceptedMissions`, `_activeMissionIndex`, `_missionsDirty`, `timeSinceServerMissionThink`.
#[derive(Debug, Clone)]
pub struct PlayerMissions {
    pub accepted: Vec<MissionInstance>,
    pub active_index: i32,
    pub dirty: bool,
    pub time_since_think: f32,
}

impl Default for PlayerMissions {
    fn default() -> Self {
        Self { accepted: Vec::new(), active_index: -1, dirty: false, time_since_think: 0.0 }
    }
}

pub fn enabled(world: &World) -> bool {
    world.get_resource::<MissionData>().is_none_or(|d| d.enabled)
}

pub fn of(world: &World, player: Entity) -> Option<&PlayerMissions> {
    world.get::<Player>(player).map(|p| &p.missions)
}

/// The player's missions to change; the player itself doesn't count as changed.
pub fn of_mut(world: &mut World, player: Entity) -> Option<&mut PlayerMissions> {
    world.get_mut::<Player>(player).map(|p| &mut p.into_inner().missions)
}

fn any(world: &World, player: Entity, test: impl Fn(&MissionInstance) -> bool) -> bool {
    of(world, player).is_some_and(|m| m.accepted.iter().any(test))
}

/// port: BasePlayer.HasAttemptedMission
#[crate::probe::hit]
pub fn has_attempted_mission(world: &World, player: Entity, mission: u32) -> bool {
    any(world, player, |m| m.mission_id == mission)
}

/// port: BasePlayer.IsAnyMissionActive
#[crate::probe::hit]
pub fn is_any_mission_active(world: &World, player: Entity) -> bool {
    any(world, player, MissionInstance::is_active)
}

/// port: BasePlayer.HasCompletedMission
#[crate::probe::hit]
pub fn has_completed_mission(world: &World, player: Entity, mission: u32) -> bool {
    any(world, player, |m| m.mission_id == mission && m.status == MissionStatus::Completed)
}

/// port: BasePlayer.HasFailedMission
#[crate::probe::hit]
pub fn has_failed_mission(world: &World, player: Entity, mission: u32) -> bool {
    any(world, player, |m| m.mission_id == mission && m.status == MissionStatus::Failed)
}

/// port: BasePlayer.HasActiveMission — the index decides; vanilla only warns when no instance agrees.
#[crate::probe::hit]
pub fn has_active_mission(world: &World, player: Entity) -> bool {
    get_active_mission_index(world, player) != -1
}

/// port: BasePlayer.GetActiveMissionIndex
#[crate::probe::hit]
pub fn get_active_mission_index(world: &World, player: Entity) -> i32 {
    of(world, player).map_or(-1, |m| m.active_index)
}

/// port: BasePlayer.SetActiveMissionIndex
#[crate::probe::hit]
pub fn set_active_mission_index(world: &mut World, player: Entity, index: i32) {
    if let Some(m) = of_mut(world, player) {
        m.active_index = index;
    }
    // TODO(exact): in the tutorial, TutorialIsland.OnPlayerStartedMission.
}

/// port: BasePlayer.GetActiveMissionInstance
#[crate::probe::hit]
pub fn get_active_mission_instance(world: &World, player: Entity) -> Option<&MissionInstance> {
    let m = of(world, player)?;
    usize::try_from(m.active_index).ok().and_then(|i| m.accepted.get(i))
}

/// port: IMissionProvider.HasPlayerRecentlyCompletedMission — completed here under 5 s ago.
#[crate::probe::hit]
pub fn has_recently_completed_mission(world: &World, player: Entity, provider: u64) -> bool {
    any(world, player, |m| {
        m.status == MissionStatus::Completed
            && m.provider_id == provider
            && m.end_time_utc_seconds != i64::MIN
            && scaled_seconds_since(world, m.end_time_utc_seconds) < 5.0
    })
}

/// `(UtcNow - since) * time.missiontimerscale`.
pub fn scaled_seconds_since(world: &World, since: i64) -> f32 {
    let scale = world
        .get_resource::<crate::conn::convars::ConsoleVars>()
        .and_then(|v| v.get("time.missiontimerscale")?.parse::<f32>().ok())
        .unwrap_or(1.0);
    (i64::from(crate::persist::epoch_now(world)) - since) as f32 * scale // as-ok: C# (float)long
}

/// port: BasePlayer.CanAcceptMission
#[crate::probe::hit]
pub fn can_accept_mission(world: &World, player: Entity, mission: u32, def: &MissionDef) -> bool {
    if has_active_mission(world, player) {
        return false;
    }
    let met = |&(id, status): &(u32, MissionStatus)| any(world, player, |m| m.mission_id == id && m.status == status);
    if !def.prerequisites.iter().all(met) {
        return false;
    }
    if def.repeat_success < 0 && def.repeat_failed < 0 {
        return !has_completed_mission(world, player, mission);
    }
    if (has_completed_mission(world, player, mission) && def.repeat_success <= -1)
        || (has_failed_mission(world, player, mission) && def.repeat_failed <= -1)
    {
        return false;
    }
    !any(world, player, |m| {
        let delay = match m.status {
            MissionStatus::Completed => def.repeat_success,
            MissionStatus::Failed => def.repeat_failed,
            _ => 0,
        };
        m.mission_id == mission && m.end_time_utc_seconds != i64::MIN && scaled_seconds_since(world, m.end_time_utc_seconds) < delay as f32
    })
}

/// port: BasePlayer.MissionsDirty
#[crate::probe::hit]
pub fn missions_dirty(world: &mut World, player: Entity, save_immediately: bool) {
    if !enabled(world) {
        return;
    }
    if let Some(m) = of_mut(world, player) {
        m.dirty = true;
    }
    if save_immediately {
        save_missions_if_dirty(world, player);
    }
}

/// port: BasePlayer.SaveMissionsIfDirty
#[crate::probe::hit]
pub fn save_missions_if_dirty(world: &mut World, player: Entity) {
    if !of(world, player).is_some_and(|m| m.dirty) || !enabled(world) {
        return;
    }
    let saved = crate::missions::save::player_state_missions(world, player);
    let Some(userid) = world.get::<Player>(player).map(|p| p.userid) else { return };
    crate::persist::player_states::set_missions(world, userid, saved);
    if let Some(m) = of_mut(world, player) {
        m.dirty = false;
    }
    world.entity_mut(player).insert(super::NetworkDirty);
}

/// port: BasePlayer.ProcessMissionEvent(MissionEventType,MissionEventPayload,Single)
#[crate::probe::hit]
pub fn process_mission_event(world: &mut World, player: Entity, kind: i32, payload: &MissionEventPayload, amount: f32) {
    if !enabled(world) {
        return;
    }
    for i in 0..of(world, player).map_or(0, |m| m.accepted.len()) {
        crate::missions::process_mission_event(world, player, i, kind, payload, amount);
    }
}

/// port: BasePlayer.ProcessMissionEvent(MissionEventType,Int32,Single)
#[crate::probe::hit]
pub fn process_mission_event_int(world: &mut World, player: Entity, kind: i32, identifier: i32, amount: f32) {
    let payload = MissionEventPayload { int_identifier: identifier, ..Default::default() };
    process_mission_event(world, player, kind, &payload, amount);
}

/// port: BasePlayer.ProcessMissionEvent(MissionEventType,NetworkableId,Single)
#[crate::probe::hit]
pub fn process_mission_event_net(world: &mut World, player: Entity, kind: i32, identifier: u64, amount: f32) {
    let payload = MissionEventPayload { network_identifier: identifier, ..Default::default() };
    process_mission_event(world, player, kind, &payload, amount);
}
