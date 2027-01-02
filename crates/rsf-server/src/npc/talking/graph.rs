//! The ConversationData walk the server does: branch nodes resolved to a speech node, each
//! response's condition states, and the speech node forced on a player.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::ConversationResponseStatesList;

use super::conditions;
use crate::deployable::ctx::{self, Args};
use crate::truth::conversations::{Action, ConversationData, ControlKind, Node, SpeechNode};

/// port: ConversationData.GetFirstSpeechNodeFrom — follows branch nodes from `guid`; the speech
/// node's index, `-1` when the walk ends anywhere else.
#[crate::probe::port(ent = None, player = player, vector = skip("the provider arg and the ConversationData asset aren't recorded"))]
pub fn first_speech_node_from(world: &mut World, player: Entity, npc: Entity, conv: &ConversationData, guid: &str) -> i32 {
    let mut node = conv.node(guid);
    while let Some(Node::Control(c)) = node
        && let ControlKind::Branch { condition, on_true, on_false } = &c.kind
    {
        let next = if conditions::passes(world, player, npc, condition) { on_true } else { on_false };
        node = conv.node(next);
    }
    match node {
        Some(Node::Speech(s)) => conv.speech_node_index(&s.guid),
        _ => -1,
    }
}

/// `ConversationResponseStatesList` of `node`'s responses' `PassesConditions`, encoded (empty
/// for no node), as `ClientRPC`'s proto argument (unprefixed: `NetWrite.Proto`).
pub fn response_states(world: &mut World, player: Entity, npc: Entity, node: Option<&SpeechNode>) -> Vec<u8> {
    let list = node.map_or_else(Vec::new, |n| n.responses.iter().map(|r| conditions::passes_all(world, player, npc, &r.conditions)).collect());
    ConversationResponseStatesList { list }.to_bytes().unwrap_or_default()
}

/// port: NPCTalking.ForceSpeechNode — `Client_ForceSpeechNode(index, states)`.
#[crate::probe::port(this = npc, player = player, vector = super::vector::force_speech_node)]
pub fn force_speech_node(world: &mut World, npc: Entity, player: Entity, conv: &ConversationData, index: i32) {
    if world.get_entity(player).is_err() {
        return;
    }
    let states = response_states(world, player, npc, conv.speech_node(index));
    let mut args = Args::new().i32(index).0;
    args.extend(states);
    ctx::rpc_player(world, npc, player, "Client_ForceSpeechNode", Args(args));
}

/// port: ConversationData.ResponseNode.GetActionString
#[crate::probe::hit]
pub fn action_string(a: &Action) -> Option<String> {
    match a {
        Action::None => Some(String::new()),
        Action::Custom(s) => Some(s.clone()),
        Action::AssignMission(m) => Some(m.as_deref().filter(|m| !m.trim().is_empty()).map_or_else(String::new, |m| format!("assignmission {m}"))),
    }
}

/// The speech node index `ActionEventOtherPlayerInvokedData` leads to.
pub fn other_player_invoked(conv: &ConversationData) -> i32 {
    conv.control_target(|k| if let ControlKind::OtherPlayerInvoked(g) = k { Some(g) } else { None })
}

/// The node for a mission this conversation completed: `ActionEventMissionCompletedNodeData`'s, else none.
pub fn mission_completed(conv: &ConversationData, mission: u32) -> &str {
    conv.control.iter().find_map(|n| if let ControlKind::MissionCompleted(t) = &n.kind { Some(t.of(mission)) } else { None }).unwrap_or_default()
}

/// The speech node index `ActionEventPlayerTooPoorNodeData` leads to.
pub fn player_too_poor(conv: &ConversationData) -> i32 {
    conv.control_target(|k| if let ControlKind::PlayerTooPoor(g) = k { Some(g) } else { None })
}
