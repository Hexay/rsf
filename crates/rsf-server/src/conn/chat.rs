//! `ConVar.Chat`'s server broadcasts: `chat.add` lines to every connected player.

use bevy_ecs::prelude::*;

use super::connection;
use crate::entity::network::subscribers_in_order;
use crate::entity::player::Player;
use crate::entity::rpc::command;

/// `Chat.ChatChannel.Server`.
const CHANNEL_SERVER: &str = "2";

/// port: ConVar.Chat.BroadcastPlayerAction(BasePlayer,string) — `<color=#eee>SERVER</color> <name>
/// <action>` to each active player, then `RecordPlayerAction`. Harmony
/// patches run first (`plugins::route_server`).
#[crate::probe::hit]
pub fn broadcast_player_action(world: &mut World, subject: Option<Entity>, action: &str) {
    if !crate::plugins::route_server::player_action(world, subject, action, None) {
        player_action_unrouted(world, subject, action, None);
    }
}

/// port: ConVar.Chat.BroadcastPlayerAction(BasePlayer,string,BasePlayer,string)
#[crate::probe::hit]
pub fn broadcast_player_action2(
    world: &mut World,
    a: Option<Entity>,
    middle: &str,
    b: Option<Entity>,
    suffix: &str,
) {
    if !crate::plugins::route_server::player_action(world, a, middle, Some((b, suffix))) {
        player_action_unrouted(world, a, middle, Some((b, suffix)));
    }
}

/// Both BroadcastPlayerAction overloads without Harmony routing; `b` = (subjectB, suffix).
pub fn player_action_unrouted(world: &mut World, a: Option<Entity>, middle: &str, b: Option<(Option<Entity>, &str)>) {
    let Some((b, suffix)) = b else {
        for viewer in subscribers_in_order(world) {
            let name = a.map_or_else(|| "SERVER".to_owned(), |s| name_stream_safe(world, viewer, s));
            let line = format!("<color=#eee>SERVER</color> {} {middle}", escape_rich_text(&name));
            chat_add(world, viewer, line);
        }
        let message = format!("{} {middle}", subject_name(world, a));
        record_player_action(world, &message, a);
        return;
    };
    for viewer in subscribers_in_order(world) {
        let name = |s: Option<Entity>| {
            escape_rich_text(&s.map_or_else(|| "SERVER".to_owned(), |s| name_stream_safe(world, viewer, s)))
        };
        let line = format!("<color=#eee>SERVER</color> {}{middle}{}{suffix}", name(a), name(b));
        chat_add(world, viewer, line);
    }
    let message = format!("{}{middle}{}{suffix}", subject_name(world, a), subject_name(world, b));
    record_player_action(world, &message, a);
}

fn subject_name(world: &World, s: Option<Entity>) -> String {
    s.map_or_else(|| "SERVER".to_owned(), |s| crate::admin::display_name(world, s))
}

/// port: ConVar.Chat.RecordPlayerAction — the chat history is RCON's only.
#[crate::probe::hit]
pub fn record_player_action(world: &World, message: &str, subject: Option<Entity>) {
    let user_id = subject.map_or_else(|| "0".to_owned(), |s| crate::admin::userid(world, s).to_string());
    let username = subject_name(world, subject);
    crate::rcon::chat(world, |time| crate::rcon::ChatEntry {
        channel: 2,
        message: message.to_owned(),
        user_id,
        username,
        color: "#eee".to_owned(),
        time,
    });
}

/// port: ConVar.Chat.Broadcast — `chat.add 2 0 "<color=…>user</color> message"` to every connected
/// connection; recorded for RCON only. Our callers pass userid 0. Harmony patches run first
/// (`plugins::route_server`).
#[crate::probe::hit]
pub fn broadcast(world: &mut World, message: &str, username: &str, color: &str) {
    if !crate::plugins::route_server::broadcast(world, message, username, color, 0) {
        broadcast_unrouted(world, message, username, color, 0);
    }
}

/// [`broadcast`] without Harmony routing (a patched Broadcast's original; plugins' own calls).
pub fn broadcast_unrouted(world: &mut World, message: &str, username: &str, color: &str, userid: u64) {
    if crate::plugins::server_hooks::server_message(world, message, username, color, userid) {
        return;
    }
    let text = format!("<color={color}>{}</color> {message}", escape_rich_text(username));
    broadcast_to_all_clients(world, "chat.add", &[CHANNEL_SERVER.into(), "0".into(), text]);
    crate::rcon::chat(world, |time| crate::rcon::ChatEntry {
        channel: 2,
        message: message.to_owned(),
        user_id: userid.to_string(),
        username: username.to_owned(),
        color: color.to_owned(),
        time,
    });
}

/// port: ConsoleNetwork.BroadcastToAllClients — to every `connected` connection, player or not.
#[crate::probe::hit]
pub fn broadcast_to_all_clients(world: &mut World, cmd: &str, args: &[String]) {
    let mut conns: Vec<_> = world
        .query::<&super::Connection>()
        .iter(world)
        .filter(|c| c.connected)
        .map(|c| c.id)
        .collect();
    conns.sort();
    let line = rsf_net::ConsoleCommandS2C(crate::entity::rpc::build_command(cmd, args));
    let mut out = world.resource_mut::<crate::net::Outbox>();
    for conn in conns {
        out.send_payload(conn, &line, crate::net::SendInfo::RELIABLE);
    }
}

/// port: BasePlayer.ChatMessage — `chat.add 2 0 msg` to that player.
#[crate::probe::hit]
pub fn chat_add(world: &mut World, player: Entity, msg: String) {
    command(world, player, "chat.add", &[CHANNEL_SERVER.into(), "0".into(), msg]);
}

/// port: NameHelper.GetPlayerNameStreamSafe — the target's name unless the viewer's client runs
/// `global.streamermode`. TODO: RandomUsernames.Get for streamer mode (not in Assembly-CSharp).
#[crate::probe::hit]
fn name_stream_safe(world: &World, from: Entity, target: Entity) -> String {
    let streamer = world
        .get::<Player>(from)
        .and_then(|p| p.owner)
        .and_then(|c| connection(world, c))
        .and_then(|c| c.info.get("global.streamermode").cloned())
        .is_some_and(|v| crate::console_args::Args(vec![v]).bool(0));
    if streamer {
        tracing::debug!("streamer-mode names are not ported; sending the display name");
    }
    world.get::<Player>(target).map(|p| p.name.clone()).unwrap_or_default()
}

/// port: StringEx.EscapeRichText — `<` / `>` / `\` broken with a zero-width space.
#[crate::probe::hit]
pub fn escape_rich_text(s: &str) -> String {
    s.replace('<', "<\u{200b}")
        .replace('>', "\u{200b}>")
        .replace('\\', "\\\u{200b}")
}
