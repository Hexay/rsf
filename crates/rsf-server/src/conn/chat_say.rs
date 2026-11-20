//! `ConVar.Chat`'s player chat: `chat.say` and the other `*say` commands (`sayImpl` / `sayAs`).
//! Global, team and clan chat reach players; card tables are not ported (cards chat reaches
//! nobody) and `chat.localsay` is off by default (`chat.localchat`). `Chat.Record` only feeds
//! RCON (no `chat.tail` history); no emoji checks or server log.

use bevy_ecs::prelude::*;

use super::{Connection, chat::escape_rich_text};
use crate::users::UserGroup;
use crate::console_args::Args;
use crate::entity::player::{Player, flags};
use crate::entity::rpc::build_command;
use crate::net::{ConnId, Outbox, SendInfo};
use crate::sim::SimTime;

/// `Chat.ChatChannel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Global = 0,
    Team = 1,
    Cards = 3,
    Local = 4,
    Clan = 5,
}

impl Channel {
    pub fn of(v: i64) -> Option<Channel> {
        Some(match v {
            0 => Channel::Global,
            1 => Channel::Team,
            3 => Channel::Cards,
            4 => Channel::Local,
            5 => Channel::Clan,
            _ => return None,
        })
    }
}

/// `BasePlayer.NextChatTime` (realtime seconds; 0 until the first message).
#[derive(Component, Debug, Default)]
pub struct NextChatTime(pub f32);

/// The channel a `chat.<sub>` command says on; `None` for any other command (`localsay` while
/// `chat.localchat` is off included: the command runs and does nothing).
pub fn channel(sub: &str) -> Option<Option<Channel>> {
    Some(match sub {
        "say" => Some(Channel::Global),
        "localsay" => None,
        "teamsay" => Some(Channel::Team),
        "cardgamesay" => Some(Channel::Cards),
        "clansay" => Some(Channel::Clan),
        _ => return None,
    })
}

/// port: ConVar.Chat.say — `sayImpl(Global, arg)` (`chat.globalchat` is not ported: on). Harmony
/// patches run first (`plugins::route_server`).
#[crate::probe::hit]
pub fn say(world: &mut World, conn: ConnId, player: Entity, args: &str) {
    crate::plugins::route_server::say(world, player, args, |w, args| say_impl(w, conn, player, Channel::Global, args));
}

/// port: ConVar.Chat.sayImpl — admins and developers skip the rate limit; anyone else waits 1.5 s
/// between messages, and each early one adds 2 s (kicked past 120 s). The wait resets when
/// `sayAs` refuses the message. Harmony patches run first (`plugins::route_server`).
#[crate::probe::hit]
pub fn say_impl(world: &mut World, conn: ConnId, player: Entity, ch: Channel, args: &str) {
    crate::plugins::route_server::say_impl(world, player, ch as i32, args, |w, ch, args| {
        if let Some(ch) = Channel::of(ch.into()) {
            say_impl_unrouted(w, conn, player, ch, args);
        }
    });
}

/// [`say_impl`] without Harmony routing.
pub fn say_impl_unrouted(world: &mut World, conn: ConnId, player: Entity, ch: Channel, args: &str) {
    let now = world.resource::<SimTime>().seconds();
    let privileged = world
        .get::<Player>(player)
        .is_some_and(|p| p.has(flags::IS_ADMIN) || p.has(flags::IS_DEVELOPER));
    if !privileged {
        let next = world.get::<NextChatTime>(player).map_or(0.0, |n| n.0);
        let next = if next == 0.0 { now - 30.0 } else { next };
        if next > now {
            let next = next + 2.0;
            world.entity_mut(player).insert(NextChatTime(next));
            let wait = next - now;
            // .NET's "0" format rounds half away from zero.
            let text = format!("You're chatting too fast - try again in {} seconds", (wait + 0.5).round());
            send(world, conn, &build_command("chat.add", &["2".into(), "0".into(), text]));
            if wait > 120.0 {
                super::kick(world, conn, "Chatting too fast");
            }
            return;
        }
    }
    let text = Args::parse(args).get_or(0, "text").to_owned();
    let said = say_as(world, player, ch, &text);
    let next = if said { now + 1.5 } else { now };
    world.entity_mut(player).insert(NextChatTime(next));
}

/// port: ConVar.Chat.sayAs — muted and banned senders refused; the text without line breaks,
/// trimmed, at most 128 chars, not a `/` or `\` command, rich text escaped; recorded (RCON) on
/// any channel; global chat goes to every connection, team chat to the team's online members,
/// clan chat through the clan backend (`clans::chat`).
#[crate::probe::hit]
fn say_as(world: &mut World, player: Entity, ch: Channel, message: &str) -> bool {
    let Some(p) = world.get::<Player>(player) else {
        return false;
    };
    let (userid, name) = (p.userid, p.name.clone());
    let developer = p.has(flags::IS_DEVELOPER);
    if p.has(flags::CHAT_MUTE) {
        return false;
    }
    let group = crate::users::group_of(world, userid);
    if group == UserGroup::Banned {
        return false;
    }
    let text: String = message
        .chars()
        .filter(|c| !matches!(c, '\n' | '\r' | '\u{b}' | '\u{2028}' | '\u{2029}'))
        .collect::<String>()
        .trim()
        .chars()
        .take(128)
        .collect();
    if crate::plugins::chat(world, player, &text, ch as i32) {
        return false;
    }
    if text.is_empty() || text.starts_with('/') || text.starts_with('\\') {
        return false;
    }
    let text = escape_rich_text(&text);
    let color = name_color(group, developer);
    crate::rcon::chat(world, |time| crate::rcon::ChatEntry {
        channel: ch as i32,
        message: text.clone(),
        user_id: userid.to_string(),
        username: name.clone(),
        color: color.to_owned(),
        time,
    });
    let name = escape_rich_text(&name);
    let conns: Vec<ConnId> = match ch {
        Channel::Global => world
            .query::<&Connection>()
            .iter(world)
            .filter(|c| c.connected)
            .map(|c| c.id)
            .collect(),
        Channel::Team => match team_connections(world, userid) {
            Some(conns) => conns,
            None => return false,
        },
        Channel::Clan => return crate::clans::chat::say(world, player, userid, &name, &text),
        Channel::Cards | Channel::Local => return false,
    };
    let args = [(ch as i32).to_string(), userid.to_string(), text, name, color.to_owned(), "1".to_owned()];
    let line = build_command("chat.add2", &args);
    for c in conns {
        send(world, c, &line);
    }
    true
}

/// port: RelationshipManager.FindPlayersTeam — `None`
/// without a team; members in team order that are active and connected.
/// port: PlayerTeam.GetOnlineMemberConnections
#[crate::probe::hit]
fn team_connections(world: &World, userid: u64) -> Option<Vec<ConnId>> {
    let team = crate::teams::find(world, world.get_resource::<crate::teams::Teams>()?.players_team(userid)?)?;
    Some(
        team.members
            .iter()
            .filter_map(|&m| crate::admin::find_by_id(world, m))
            .filter_map(|p| world.get::<Player>(p).and_then(|p| p.owner))
            .collect(),
    )
}

/// port: Chat.GetNameColor — owners and moderators (`ServerUsers` group) green, developers
/// orange, everyone else blue.
#[crate::probe::hit]
pub fn name_color(group: UserGroup, developer: bool) -> &'static str {
    match (developer, group) {
        (true, _) => "#fa5",
        (false, UserGroup::Owner | UserGroup::Moderator) => "#af5",
        _ => "#5af",
    }
}

fn send(world: &mut World, conn: ConnId, line: &str) {
    world.resource_mut::<Outbox>().send_payload(
        conn,
        &rsf_net::ConsoleCommandS2C(line.to_owned()),
        SendInfo::RELIABLE,
    );
}
