//! port: NPCTalking — the conversation RPCs any talking NPC shares: who is conversing
//! (`conversingPlayers`, the player's `activeTalkingToNpc`), begin / end, the response a player
//! pressed. The graph walk is `graph`, conditions `conditions`, action strings `action`; a
//! provider type's overrides are `provider`'s.

mod action;
mod conditions;
mod graph;
mod mission;
pub mod provider;
pub mod scenario;
mod vector;

pub use action::ActionPlayer;

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use crate::deployable::ctx::{self, Args};
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::truth::conversations::{ConversationData, SpeechKind};
use crate::vector::RpcRead;

pub const SERVER_BEGIN_TALKING: u32 = 2_112_414_875;
pub const SERVER_END_TALKING: u32 = 1_597_539_152;
pub const SERVER_RESPONSE_PRESSED: u32 = 2_713_250_658;
pub const SERVER_REWARD_CHOICE_SELECTED: u32 = 458_746_537;

/// `NPCTalking.conversingPlayers`, in list order.
#[derive(Component, Debug, Clone, Default)]
pub struct Conversing(pub Vec<Entity>);

/// `BasePlayer.activeTalkingToNpc`.
#[derive(Component, Debug, Clone, Copy)]
pub struct TalkingTo(pub Entity);

/// The NPCTalking RPCs on a provider whose type `provider::ported` covers (others stay unported).
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let known = [SERVER_BEGIN_TALKING, SERVER_END_TALKING, SERVER_RESPONSE_PRESSED, SERVER_REWARD_CHOICE_SELECTED];
    if !known.contains(&msg.name_id) || !provider::ported(world, target) {
        return Ok(false);
    }
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, target, msg.name_id) else { return Ok(false) };
    if !crate::rpc_surface::dispatch::conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    match msg.name_id {
        SERVER_BEGIN_TALKING => server_begin_talking(world, target, player, RpcRead(msg.args.clone())),
        SERVER_END_TALKING => on_conversation_ended(world, target, player),
        SERVER_REWARD_CHOICE_SELECTED => {
            let mut r = NetReader::new(&msg.args);
            let (Ok(mission), Ok(choice)) = (r.u32(), r.i32()) else { return Err(RpcError::InHandler("Server_RewardChoiceSelected")) };
            crate::missions::reward_choice_selected(world, player, mission, choice);
        }
        _ => response_pressed(world, target, player, RpcRead(msg.args.clone())).map_err(|_| RpcError::InHandler("Server_ResponsePressed"))?,
    }
    Ok(true)
}

fn conversing(world: &World, npc: Entity) -> Vec<Entity> {
    world.get::<Conversing>(npc).map(|c| c.0.clone()).unwrap_or_default()
}

fn set_conversing(world: &mut World, npc: Entity, list: Vec<Entity>) {
    world.entity_mut(npc).insert(Conversing(list));
}

/// port: NPCTalking.CanTalkTo — on the ground or flying.
#[crate::probe::hit]
fn can_talk_to(world: &World, player: Entity) -> bool {
    crate::entity::standing::is_on_ground(world, player) || crate::entity::standing::is_flying(world, player)
}

/// port: NPCTalking.Server_BeginTalking(BasePlayer) — a mission this very conversation completed opens its own node, or none.
#[crate::probe::port(this = npc, vector = vector::begin_talking)]
pub fn begin_talking(world: &mut World, npc: Entity, ply: Entity) {
    let player = ply;
    if !can_talk_to(world, player) {
        return;
    }
    cleanup_conversing_players(world, npc);
    let active = mission::active(world, player);
    mission::on_conversation_event(world, npc, player, 1.0);
    let completed = active.is_some_and(|m| crate::entity::player_missions::has_completed_mission(world, player, m));
    let Some(conv) = provider::conversation_for(world, npc) else {
        return on_conversation_ended(world, npc, player);
    };
    if conversing(world, npc).contains(&player) {
        on_conversation_ended(world, npc, player);
    }
    let mut list = conversing(world, npc);
    list.push(player);
    set_conversing(world, npc, list);
    set_active_talking_to_npc(world, player, npc);
    provider::update_flags(world, npc);
    let entry = if completed { graph::mission_completed(&conv, active.unwrap_or_default()) } else { conv.entry_resulting.as_str() };
    if entry.trim().is_empty() && !completed {
        return on_conversation_ended(world, npc, player);
    }
    let index = graph::first_speech_node_from(world, player, npc, &conv, entry);
    let states = graph::response_states(world, player, npc, conv.speech_node(index).filter(|_| !completed));
    if !completed {
        mission::send_can_accept_missions(world, npc, player);
    }
    let mut args = Args::new().i32(provider::conversation_index(world, npc, &conv.shortname)).i32(index).bool(completed).0;
    args.extend(states);
    ctx::rpc_player(world, npc, player, "Client_StartConversation", Args(args));
}

/// port: NPCTalking.Server_BeginTalking(RPCMessage) — the RPC's overload.
#[crate::probe::port(this = npc, player = player, vector = skip("overload: vector::begin_talking invokes both"))]
fn server_begin_talking(world: &mut World, npc: Entity, player: Entity, _msg: RpcRead) {
    begin_talking(world, npc, player);
}

/// port: NPCTalking.Server_OnConversationEnded
#[crate::probe::port(this = npc)]
pub fn on_conversation_ended(world: &mut World, npc: Entity, player: Entity) {
    mission::on_conversation_event(world, npc, player, 0.0);
    let list = conversing(world, npc);
    if !list.contains(&player) {
        return;
    }
    clear_active_talking_to_npc(world, player);
    set_conversing(world, npc, list.into_iter().filter(|&p| p != player).collect());
}

/// port: NPCTalking.ForceEndConversation
#[crate::probe::port(this = npc)]
pub fn force_end_conversation(world: &mut World, npc: Entity, player: Entity) {
    ctx::rpc_player(world, npc, player, "Client_EndConversation", Args::new());
    on_conversation_ended(world, npc, player);
}

/// port: NPCTalking.CleanupConversingPlayers — gone players drop out; dead, sleeping or
/// disconnected ones end their conversation.
#[crate::probe::port(this = npc)]
pub fn cleanup_conversing_players(world: &mut World, npc: Entity) {
    for p in conversing(world, npc).into_iter().rev() {
        let Some(pl) = world.get::<Player>(p) else {
            let list = conversing(world, npc).into_iter().filter(|&q| q != p).collect();
            set_conversing(world, npc, list);
            continue;
        };
        let gone = pl.has(crate::entity::player::flags::SLEEPING) || pl.owner.is_none();
        if gone || crate::combat::state::is_dead(world, p) {
            on_conversation_ended(world, npc, p);
        }
    }
}

/// port: BasePlayer.SetActiveTalkingToNpc
#[crate::probe::hit]
fn set_active_talking_to_npc(world: &mut World, player: Entity, npc: Entity) {
    if world.get::<TalkingTo>(player).is_some_and(|t| t.0 == npc) {
        return;
    }
    end_active_conversation(world, player);
    world.entity_mut(player).insert(TalkingTo(npc));
}

/// port: BasePlayer.ClearActiveTalkingToNpc
#[crate::probe::hit]
fn clear_active_talking_to_npc(world: &mut World, player: Entity) {
    world.entity_mut(player).remove::<TalkingTo>();
}

/// port: BasePlayer.EndActiveConversation (StartSleeping, OnDisconnected, OnDied).
#[crate::probe::hit]
pub fn end_active_conversation(world: &mut World, player: Entity) {
    if let Some(TalkingTo(npc)) = world.get::<TalkingTo>(player).copied()
        && world.get_entity(npc).is_ok()
    {
        on_conversation_ended(world, npc, player);
    }
}

/// port: NPCTalking.Server_ResponsePressed — TODO the sell-animals node (its provider is not `provider::ported`).
/// `Err`: a read past the body's end or a node index out of range, which throw in C# (the RPC error kick).
#[crate::probe::port(this = npc)]
pub fn response_pressed(world: &mut World, npc: Entity, player: Entity, msg: RpcRead) -> Result<(), ()> {
    let mut r = NetReader::new(&msg.0);
    let node = r.i32().map_err(drop)?;
    let response = r.i32().map_err(drop)?;
    let (previewed, picked) = (r.u32().map_err(drop)?, r.u32().map_err(drop)?);
    let _animal = r.u64().map_err(drop)?;
    let Some(conv) = provider::conversation_for(world, npc) else { return Ok(()) };
    let speech = usize::try_from(node).ok().and_then(|i| conv.speech.get(i)).ok_or(())?;
    if let SpeechKind::MissionList(list) = &speech.kind {
        if let Some(guid) = mission::picked(world, npc, list, picked) {
            go_to(world, npc, player, &conv, &guid);
        }
        return Ok(());
    }
    let Some(resp) = usize::try_from(response).ok().and_then(|i| speech.responses.get(i)) else {
        return Ok(());
    };
    if speech.kind == SpeechKind::MissionPreview && response == 0 {
        mission::try_assign_mission_to_player(world, npc, player, previewed);
    }
    if !resp.conditions.is_empty() {
        provider::update_flags(world, npc);
    }
    let passed = conditions::passes_all(world, player, npc, &resp.conditions);
    if passed && let Some(a) = graph::action_string(&resp.action).filter(|a| !a.is_empty()) {
        action::on_conversation_action(world, npc, player, &a);
    }
    let guid = if passed { resp.resulting.clone() } else { conditions::failed_speech_node(world, player, npc, &resp.conditions) };
    go_to(world, npc, player, &conv, &guid);
    Ok(())
}

/// The speech node `guid` leads to, else the conversation's end.
fn go_to(world: &mut World, npc: Entity, player: Entity, conv: &ConversationData, guid: &str) {
    match graph::first_speech_node_from(world, player, npc, conv, guid) {
        -1 => force_end_conversation(world, npc, player),
        index => graph::force_speech_node(world, npc, player, conv, index),
    }
}
