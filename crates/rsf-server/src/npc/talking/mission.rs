//! The NPCs that offer missions: `NPCMissionProvider` its conversation's, `NPCSimpleMissionProvider` a list.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{MissionAcceptState, MissionAcceptStatesList};

use crate::deployable::ctx::{self, Args};
use crate::entity::Networkable;
use crate::entity::player_missions::{self as pm, event};
use crate::missions::{assign_mission, server_can_accept_mission};
use crate::truth::conversations::MissionTargets;
use crate::truth::missions::MissionData;

const SIMPLE: &str = "NPCSimpleMissionProvider";

/// `IMissionProvider`, the tutorial's left out.
fn is_provider(world: &World, npc: Entity) -> bool {
    ctx::is(world, npc, "NPCMissionProvider") || ctx::is(world, npc, SIMPLE)
}

/// `IMissionProvider.GetAllMissions` with its `ProviderID()`; `None` for another kind of NPC.
fn all_missions(world: &World, npc: Entity) -> Option<(u64, Vec<u32>)> {
    if !is_provider(world, npc) {
        return None;
    }
    let prefab = world.get::<Networkable>(npc)?.prefab_id;
    let missions = world.get_resource::<MissionData>()?.providers.get(&prefab).cloned().unwrap_or_default();
    Some((ctx::net_id(world, npc), missions))
}

/// The node a mission picked from `list` leads to: none for a mission this NPC doesn't offer. `None`: not a provider with a list.
pub(super) fn picked(world: &World, npc: Entity, list: &MissionTargets, mission: u32) -> Option<String> {
    let (_, missions) = all_missions(world, npc).filter(|_| ctx::is(world, npc, SIMPLE))?;
    Some(if missions.contains(&mission) { list.of(mission).to_owned() } else { String::new() })
}

/// port: NPCSimpleMissionProvider.TryAssignMissionToPlayer — the previewed mission's first response.
#[crate::probe::hit]
pub(super) fn try_assign_mission_to_player(world: &mut World, npc: Entity, player: Entity, mission: u32) {
    if let Some((id, missions)) = all_missions(world, npc)
        && ctx::is(world, npc, SIMPLE)
        && missions.contains(&mission)
        && server_can_accept_mission(world, player, id, mission)
    {
        assign_mission(world, player, id, mission);
    }
}

/// The player's mission in status Active.
pub(super) fn active(world: &World, player: Entity) -> Option<u32> {
    let m = pm::get_active_mission_instance(world, player)?;
    (m.status == crate::notify::mission_instance_port::MissionStatus::Active).then_some(m.mission_id)
}

/// port: NPCMissionProvider.Server_OnConversationStarted — amount 1; Server_OnConversationEnded's is 0.
/// port: NPCSimpleMissionProvider.Server_OnConversationStarted
/// port: NPCSimpleMissionProvider.Server_OnConversationEnded
#[crate::probe::hit]
pub(super) fn on_conversation_event(world: &mut World, npc: Entity, player: Entity, amount: f32) {
    if is_provider(world, npc) {
        let id = ctx::net_id(world, npc);
        pm::process_mission_event_net(world, player, event::CONVERSATION, id, amount);
    }
}

/// port: BasePlayer.Server_SendCanAcceptMissionsFromProvider
#[crate::probe::hit]
pub(super) fn send_can_accept_missions(world: &mut World, npc: Entity, player: Entity) {
    let Some((id, missions)) = all_missions(world, npc).filter(|m| !m.1.is_empty()) else { return };
    let state = |m| MissionAcceptState { provider_net_id: NetworkableId(id), mission_id: m, can_accept: server_can_accept_mission(world, player, id, m) };
    let list = MissionAcceptStatesList { mission_accept_states: missions.into_iter().map(state).collect() };
    ctx::rpc_player(world, player, player, "Client_ReceiveMissionStatesForProvider", Args(list.to_bytes().unwrap_or_default()));
}

/// port: NPCMissionProvider.OnConversationAction — `assignmission <shortname>` of a mission it offers.
/// port: NPCSimpleMissionProvider.OnConversationAction
#[crate::probe::hit]
pub(super) fn on_conversation_action(world: &mut World, npc: Entity, player: Entity, action: &str) {
    let Some((id, missions)) = all_missions(world, npc) else { return };
    let Some(name) = action.strip_prefix("assignmission ") else { return };
    if let Some(m) = world.resource::<MissionData>().by_shortname(name).filter(|m| missions.contains(m)) {
        assign_mission(world, player, id, m);
    }
}

/// port: NPCMissionProvider.Server_HasMissionAvailable
/// port: NPCSimpleMissionProvider.Server_HasMissionAvailable
#[crate::probe::hit]
pub(super) fn has_mission_available(world: &mut World, npc: Entity, player: Entity) -> bool {
    all_missions(world, npc).is_some_and(|(id, all)| all.into_iter().any(|m| server_can_accept_mission(world, player, id, m)))
}

/// `PlayerCanAcceptMission`: the condition's mission from this provider.
pub(super) fn can_accept(world: &mut World, npc: Entity, player: Entity, mission: Option<u32>) -> bool {
    let id = ctx::net_id(world, npc);
    mission.is_some_and(|m| server_can_accept_mission(world, player, id, m))
}

/// `PlayerHasRecentlyCompletedMission`
pub(super) fn recently_completed(world: &World, npc: Entity, player: Entity) -> bool {
    is_provider(world, npc) && pm::has_recently_completed_mission(world, player, ctx::net_id(world, npc))
}
