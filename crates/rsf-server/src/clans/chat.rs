//! Clan chat: `LocalClan.SendChatMessage` queues a `ChatMessageEvent`; the tracker's next
//! `HandleEvents` sends it to the clan's connected members. No `_chatHistory` (no scrollback RPC
//! here) and no companion broadcast.

use bevy_ecs::prelude::*;

use super::tracker::connected;
use super::{Clans, now};
use crate::entity::rpc::build_command;
use crate::net::{Outbox, SendInfo};

/// `ClanChatEntry` with its clan (`ChatMessageEvent`).
#[derive(Debug, Clone)]
pub struct ChatEvent {
    pub clan_id: i64,
    pub steam_id: u64,
    pub name: String,
    pub message: String,
    pub time: i64,
}

/// port: Chat.sayAs's Clan case — `Get(player.clanId)` then `SendChatMessage`; `false` without a
/// clan, for a non-member, or for a message the validator refuses.
#[crate::probe::hit]
pub fn say(world: &mut World, player: Entity, steam_id: u64, name: &str, message: &str) -> bool {
    let id = super::player::clan_id(world, player);
    if id == 0 || !world.contains_resource::<Clans>() {
        return false;
    }
    let t = now(world);
    let mut clans = world.resource_mut::<Clans>();
    if !matches!(clans.backend.get(id, t), Ok(Ok(_))) {
        return false;
    }
    if clans.backend.clan(id).and_then(|c| c.rank(steam_id)).is_none() {
        return false;
    }
    let Ok(message) = super::validator::chat_message(message) else {
        return false;
    };
    let ev = ChatEvent { clan_id: id, steam_id, name: name.to_owned(), message, time: t.ms };
    let chat = &mut clans.backend.events.chat;
    // ClanChangeTracker.ClanChatMessage: List.BinarySearch by Time, inserted at the match.
    let at = chat.partition_point(|e| e.time < ev.time);
    chat.insert(at, ev);
    true
}

/// port: ClanChangeTracker.HandleChatMessageEvent — `chat.add2` channel 5 to each connected
/// member (`TryGetClanMemberConnections`, in member order), coloured by `GetNameColor(steamId)`.
#[crate::probe::hit]
pub fn handle(world: &mut World, ev: ChatEvent) {
    let Some(members) = world.resource::<Clans>().backend.try_get(ev.clan_id).map(|c| c.members.clone()) else {
        return;
    };
    let conns: Vec<_> = members
        .iter()
        .filter_map(|m| connected(world, m.steam_id))
        .filter_map(|p| world.get::<crate::entity::player::Player>(p).and_then(|p| p.owner))
        .collect();
    if conns.is_empty() {
        return;
    }
    // No player: DeveloperList decides the developer colour, and it lists none of ours.
    let color = crate::conn::chat_say::name_color(crate::users::group_of(world, ev.steam_id), false);
    let args = [
        "5".to_owned(),
        ev.steam_id.to_string(),
        ev.message,
        ev.name,
        color.to_owned(),
        "1".to_owned(),
    ];
    let line = build_command("chat.add2", &args);
    let mut out = world.resource_mut::<Outbox>();
    for c in conns {
        out.send_payload(c, &rsf_net::ConsoleCommandS2C(line.clone()), SendInfo::RELIABLE);
    }
}
