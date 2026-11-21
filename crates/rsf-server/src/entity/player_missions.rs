//! BasePlayer's accepted-missions bookkeeping (breadth pass, unwired). Ours accepts no missions,
//! so the lists stay empty; the mission instances' own logic is BaseMission's.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

/// `BaseMission.missionsenabled` (default true).
pub const MISSIONS_ENABLED: bool = true;

/// `BaseMission.MissionInstance`, as far as BasePlayer reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissionInstance {
    pub mission_id: u32,
    pub status: i32,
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

/// `acceptedMissions`, `_activeMissionIndex` (-1), `_missionsDirty`, `timeSinceServerMissionThink`.
#[derive(Component, Debug, Clone)]
pub struct Missions {
    pub accepted: Vec<MissionInstance>,
    pub active_index: i32,
    pub dirty: bool,
    pub time_since_think: f32,
}

impl Default for Missions {
    fn default() -> Self {
        Self { accepted: Vec::new(), active_index: -1, dirty: false, time_since_think: 0.0 }
    }
}

fn missions_mut(world: &mut World, player: Entity) -> Mut<'_, Missions> {
    let mut e = world.entity_mut(player);
    e.insert_if_new(Missions::default());
    e.into_mut::<Missions>().unwrap_or_else(|| unreachable!("inserted if new"))
}

/// port: BasePlayer.GetActiveMissionIndex
#[crate::probe::hit]
pub fn get_active_mission_index(world: &World, player: Entity) -> i32 {
    world.get::<Missions>(player).map_or(-1, |m| m.active_index)
}

/// port: BasePlayer.SetActiveMissionIndex
#[crate::probe::hit]
pub fn set_active_mission_index(world: &mut World, player: Entity, index: i32) {
    missions_mut(world, player).active_index = index;
    if super::player_flags::is_in_tutorial(world, player) {
        // TODO(exact): needs BasePlayer.GetCurrentTutorialIsland / TutorialIsland.OnPlayerStartedMission.
    }
}

/// port: BasePlayer.GetActiveMissionInstance
#[crate::probe::hit]
pub fn get_active_mission_instance(world: &World, player: Entity) -> Option<&MissionInstance> {
    let m = world.get::<Missions>(player)?;
    usize::try_from(m.active_index).ok().and_then(|i| m.accepted.get(i))
}

/// port: BasePlayer.TryGetActiveMissionInstance
#[crate::probe::hit]
pub fn try_get_active_mission_instance(world: &World, player: Entity) -> Option<&MissionInstance> {
    get_active_mission_instance(world, player)
}

/// port: BasePlayer.MissionsDirty
#[crate::probe::hit]
pub fn missions_dirty(world: &mut World, player: Entity, save_immediately: bool) {
    if MISSIONS_ENABLED {
        missions_mut(world, player).dirty = true;
        if save_immediately {
            save_missions_if_dirty(world, player);
        }
    }
}

/// port: BasePlayer.SaveMissionsIfDirty
#[crate::probe::hit]
pub fn save_missions_if_dirty(world: &mut World, player: Entity) {
    if world.get::<Missions>(player).is_some_and(|m| m.dirty) && MISSIONS_ENABLED {
        // TODO(exact): needs BasePlayer.UpdatePlayerStateMissionsData (State.missions from the accepted list).
        world.entity_mut(player).insert(super::NetworkDirty);
        missions_mut(world, player).dirty = false;
    }
}

/// port: BasePlayer.ServerThinkMissions — each accepted mission thinks once a second.
#[crate::probe::hit]
pub fn server_think_missions(world: &mut World, player: Entity, delta: f32) {
    let mut m = missions_mut(world, player);
    if m.time_since_think < 1.0 {
        m.time_since_think += delta;
        return;
    }
    // TODO(exact): needs BaseMission.MissionInstance.ServerThink for each accepted mission.
    m.time_since_think = 0.0;
}

/// port: BasePlayer.ProcessMissionEvent(MissionEventType,MissionEventPayload,Single)
#[crate::probe::hit]
pub fn process_mission_event(world: &World, player: Entity, _kind: i32, _payload: &MissionEventPayload, _amount: f32) {
    if MISSIONS_ENABLED && let Some(m) = world.get::<Missions>(player) {
        for _instance in &m.accepted {
            // TODO(exact): needs BaseMission.MissionInstance.ProcessMissionEvent.
        }
    }
}

/// port: BasePlayer.ProcessMissionEvent(MissionEventType,Int32,Single)
#[crate::probe::hit]
pub fn process_mission_event_int(world: &World, player: Entity, kind: i32, identifier: i32, amount: f32) {
    let payload = MissionEventPayload { int_identifier: identifier, ..Default::default() };
    process_mission_event(world, player, kind, &payload, amount);
}

/// port: BasePlayer.ProcessMissionEvent(MissionEventType,NetworkableId,Single)
#[crate::probe::hit]
pub fn process_mission_event_net(world: &World, player: Entity, kind: i32, identifier: u64, amount: f32) {
    let payload = MissionEventPayload { network_identifier: identifier, ..Default::default() };
    process_mission_event(world, player, kind, &payload, amount);
}
