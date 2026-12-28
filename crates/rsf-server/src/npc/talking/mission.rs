//! `NPCMissionProvider`: the NPC that offers its conversation's missions.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{MissionAcceptState, MissionAcceptStatesList};

use crate::deployable::ctx::{self, Args};
use crate::entity::Networkable;
use crate::entity::player_missions::{self as pm, event};
use crate::missions::{assign_mission, server_can_accept_mission};
use crate::truth::missions::MissionData;

const TYPE: &str = "NPCMissionProvider";

/// `IMissionProvider.GetAllMissions` with its `ProviderID()`; `None` for another kind of NPC.
fn all_missions(world: &World, npc: Entity) -> Option<(u64, Vec<u32>)> {
    if !ctx::is(world, npc, TYPE) {
        return None;
    }
    let prefab = world.get::<Networkable>(npc)?.prefab_id;
    let missions = world.get_resource::<MissionData>()?.providers.get(&prefab).cloned().unwrap_or_default();
    Some((ctx::net_id(world, npc), missions))
}

/// The player's mission in status Active.
pub(super) fn active(world: &World, player: Entity) -> Option<u32> {
    let m = pm::get_active_mission_instance(world, player)?;
    (m.status == crate::notify::mission_instance_port::MissionStatus::Active).then_some(m.mission_id)
}

/// port: NPCMissionProvider.Server_OnConversationStarted — amount 1; Server_OnConversationEnded's is 0.
#[crate::probe::hit]
pub(super) fn on_conversation_event(world: &mut World, npc: Entity, player: Entity, amount: f32) {
    if ctx::is(world, npc, TYPE) {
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
#[crate::probe::hit]
pub(super) fn on_conversation_action(world: &mut World, npc: Entity, player: Entity, action: &str) {
    let Some((id, missions)) = all_missions(world, npc) else { return };
    let Some(name) = action.strip_prefix("assignmission ") else { return };
    if let Some(m) = world.resource::<MissionData>().by_shortname(name).filter(|m| missions.contains(m)) {
        assign_mission(world, player, id, m);
    }
}

/// port: NPCMissionProvider.Server_HasMissionAvailable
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
    ctx::is(world, npc, TYPE) && pm::has_recently_completed_mission(world, player, ctx::net_id(world, npc))
}
