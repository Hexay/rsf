//! Chat mute: `mute`, `unmute`, `mutelist` and the expiry sweep. The state is `PlayerState`'s
//! `chatMuted` / `chatMuteExpiryTimestamp`, mirrored in the `ChatMute` player flag.

use bevy_ecs::prelude::*;

use super::{active_players, conn_of, find_awake_or_sleeping};
use crate::conn::chat::chat_add;
use crate::console::Arg;
use crate::console::text::format_seconds_long;
use crate::entity::NetworkDirty;
use crate::entity::player::{Player, flags};
use crate::sim::SimTime;

/// `PlayerState.chatMuted` / `chatMuteExpiryTimestamp` (Epoch seconds, 0 = permanent) and
/// `BasePlayer.nextMuteCheckTime` (sim seconds).
// TODO: persist with the user's PlayerState (vanilla's player.states database); only the flag
// survives a restart, in our .sav.
#[derive(Component, Debug, Clone, Default)]
pub struct ChatMuteState {
    pub muted: bool,
    pub expiry: f64,
    pub next_check: f32,
}

fn set_muted(world: &mut World, e: Entity, muted: bool, expiry: f64) {
    let next_check = world.get::<ChatMuteState>(e).map_or(0.0, |s| s.next_check);
    world.entity_mut(e).insert((ChatMuteState { muted, expiry, next_check }, NetworkDirty));
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.set(flags::CHAT_MUTE, muted);
    }
}

/// `Arg.GetPlayerOrSleeper(0)` with a connection (so a sleeper is "Player not found" too).
fn target(world: &mut World, arg: &Arg) -> Option<Entity> {
    let s = arg.args.0.first()?.clone();
    find_awake_or_sleeping(world, &s).filter(|&e| conn_of(world, e).is_some())
}

/// port: ConVar.Admin.mute — `GetTimestamp(1, 0)`: an expiry, or 0 for permanent.
#[crate::probe::hit]
pub fn mute(world: &mut World, arg: &Arg) -> String {
    let Some(e) = target(world, arg) else {
        return "Player not found".into();
    };
    let now = crate::users::now(world);
    let expiry = arg.args.timestamp(1, 0, now);
    let msg = if expiry > 0 {
        format!("You have been muted for {}", format_seconds_long(expiry - now))
    } else {
        "You have been permanently muted".into()
    };
    chat_add(world, e, msg);
    set_muted(world, e, true, if expiry > 0 { expiry as f64 } else { 0.0 });
    String::new()
}

/// port: ConVar.Admin.unmute
#[crate::probe::hit]
pub fn unmute(world: &mut World, arg: &Arg) -> String {
    let Some(e) = target(world, arg) else {
        return "Player not found".into();
    };
    set_muted(world, e, false, 0.0);
    chat_add(world, e, "You have been unmuted".into());
    String::new()
}

/// port: ConVar.Admin.mutelist — `[{SteamId, Name}]` as indented JSON (`ReplyWith(object)`).
#[crate::probe::hit]
pub fn mutelist(world: &mut World, _: &Arg) -> String {
    #[derive(serde::Serialize)]
    #[serde(rename_all = "PascalCase")]
    struct Muted {
        steam_id: String,
        name: String,
    }
    let mut players = active_players(world);
    players.extend(super::sleeping_players(world));
    let list: Vec<Muted> = players
        .into_iter()
        .filter_map(|e| world.get::<Player>(e))
        .filter(|p| p.has(flags::CHAT_MUTE))
        .map(|p| Muted { steam_id: p.userid.to_string(), name: p.name.clone() })
        .collect();
    serde_json::to_string_pretty(&list).unwrap_or_default()
}

/// port: BasePlayer.ServerUpdatePlayerMutes — each muted player checked at most once a minute;
/// a passed expiry unmutes with "You have been unmuted".
#[crate::probe::hit]
pub fn update_player_mutes(world: &mut World) {
    let t = world.resource::<SimTime>().seconds();
    let now = crate::users::now(world) as f64;
    for e in active_players(world) {
        if !world.get::<Player>(e).is_some_and(|p| p.has(flags::CHAT_MUTE)) {
            continue;
        }
        let mut s = world.get::<ChatMuteState>(e).cloned().unwrap_or_default();
        if t <= s.next_check {
            continue;
        }
        s.next_check = t + 60.0;
        let expired = s.expiry > 0.0 && now > s.expiry;
        world.entity_mut(e).insert(s);
        if expired {
            set_muted(world, e, false, 0.0);
            chat_add(world, e, "You have been unmuted".into());
        }
    }
}
