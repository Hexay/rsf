//! Harmony routes of chat, connection and save methods (docs/server/PLUGINS-HARMONY.md), as
//! `route.rs`. Slots: Chat.sayImpl (static gate) `other` = the player's net id, `i[0]` = channel,
//! `s[0]` = the command's arguments; Chat.Broadcast (static) `s` = (message, username, color),
//! `i[0]` = userid; BasePlayer.PlayerInit (gate) `i[0]` = the connection's user id, `s[0]` = its name;
//! SaveRestore.DoAutomatedSave (gate, on the SaveRestore singleton) `i[0]` = AndWait;
//! SaveRestore.Load (static query, at plugin boot) `s[0]` = the file, `i[0]` = allowOutOfDateSaves;
//! Chat.say (static gate) as sayImpl without the channel; Chat.BroadcastPlayerAction (static)
//! `other` = subject(A)'s net id (0 = none), `s[0]` = action/middle; the four-argument one also
//! `i[0]` = subjectB's net id, `s[1]` = suffix.

use bevy_ecs::prelude::*;
use rsf_plugins::{Route, Site, patched};

use super::route::{call_mut, entity, gate};
use crate::entity::Networkable;
use crate::entity::player::Player;

fn strings(a: &str, b: &str, c: &str) -> [String; 3] {
    [a.to_owned(), b.to_owned(), c.to_owned()]
}

/// Chat.sayImpl around `body`, which gets the channel and arguments the prefixes left.
pub fn say_impl(world: &mut World, player: Entity, channel: i32, args: &str, body: impl FnOnce(&mut World, i32, &str)) {
    let Some(other) = world.get::<Networkable>(player).filter(|_| patched(Site::ChatSayImpl)).map(|n| n.id.0) else {
        return body(world, channel, args);
    };
    let call = Route { other, i: [channel.into(), 0], s: strings(args, "", ""), ..Route::default() };
    gate(world, Site::ChatSayImpl, None, call, |w, r| body(w, r.i[0] as i32, &r.s[0]));
}

/// ConVar.Chat.say around `body`, which gets the arguments the prefixes left.
pub fn say(world: &mut World, player: Entity, args: &str, body: impl FnOnce(&mut World, &str)) {
    let Some(other) = world.get::<Networkable>(player).filter(|_| patched(Site::ChatSay)).map(|n| n.id.0) else {
        return body(world, args);
    };
    let call = Route { other, s: strings(args, "", ""), ..Route::default() };
    gate(world, Site::ChatSay, None, call, |w, r| body(w, &r.s[0]));
}

/// Chat.BroadcastPlayerAction, `b` = the four-argument overload's (subjectB, suffix): true when
/// the patched method ran (the original inside it).
pub fn player_action(world: &mut World, a: Option<Entity>, middle: &str, b: Option<(Option<Entity>, &str)>) -> bool {
    let site = if b.is_some() { Site::ChatBroadcastPlayerAction2 } else { Site::ChatBroadcastPlayerAction };
    if !patched(site) {
        return false;
    }
    let id = |w: &World, e: Option<Entity>| e.and_then(|e| w.get::<Networkable>(e)).map_or(0, |n| n.id.0);
    let (bid, suffix) = b.map_or((0, ""), |(e, s)| (id(world, e), s));
    let mut call = Route { other: id(world, a), i: [bid as i64, 0], s: strings(middle, suffix, ""), ..Route::default() };
    call_mut(world, site, None, &mut call).is_some()
}

/// Chat.Broadcast: true when the patched method ran (the original inside it).
pub fn broadcast(world: &mut World, message: &str, username: &str, color: &str, userid: u64) -> bool {
    if !patched(Site::ChatBroadcast) {
        return false;
    }
    let mut call = Route { i: [userid as i64, 0], s: strings(message, username, color), ..Route::default() };
    call_mut(world, Site::ChatBroadcast, None, &mut call).is_some()
}

/// BasePlayer.PlayerInit around `body`.
pub fn player_init(world: &mut World, e: Entity, userid: u64, name: &str, body: impl FnOnce(&mut World)) {
    if !patched(Site::BasePlayerPlayerInit) {
        return body(world);
    }
    let call = Route { i: [userid as i64, 0], s: strings(name, "", ""), ..Route::default() };
    gate(world, Site::BasePlayerPlayerInit, Some(e), call, |w, _| body(w));
}

/// SaveRestore.DoAutomatedSave around `body`.
pub fn automated_save(world: &mut World, and_wait: bool, body: impl FnOnce(&mut World)) {
    if !patched(Site::SaveRestoreDoAutomatedSave) {
        return body(world);
    }
    let call = Route { i: [and_wait.into(), 0], ..Route::default() };
    gate(world, Site::SaveRestoreDoAutomatedSave, None, call, |w, _| body(w));
}

/// SaveRestore.Load, replayed once the plugins are up (vanilla loads them first): patches see the
/// call and its result, but the world is already loaded (a prefix's skip changes nothing).
/// Bootstrap.StartupShared (ItemManager.Initialize: the host's items are up) precedes it and
/// ServerMgr.OpenConnection follows it the same way, with no-op bodies.
pub(super) fn boot_load(world: &mut World) {
    if patched(Site::BootstrapStartupShared) {
        call_mut(world, Site::BootstrapStartupShared, None, &mut Route::default());
    }
    if patched(Site::SaveRestoreLoad) {
        let file = world.get_resource::<crate::persist::Persist>().and_then(|p| p.path.as_ref()).map(|p| p.display().to_string());
        let mut call = Route { s: strings(&file.unwrap_or_default(), "", ""), ..Route::default() };
        call_mut(world, Site::SaveRestoreLoad, None, &mut call);
    }
    if patched(Site::ServerMgrOpenConnection) {
        call_mut(world, Site::ServerMgrOpenConnection, None, &mut Route { i: [1, 0], ..Route::default() });
    }
}

/// `route::original` for these sites. A plugin's own PlayerInit has no connection to init: no-op.
pub(super) fn original(world: &mut World, site: Site, _e: Option<Entity>, call: &Route) -> f64 {
    let yes = |b: bool| f64::from(u8::from(b));
    match site {
        Site::ChatSayImpl => {
            let player = entity(world, call.other);
            let conn = player.and_then(|p| world.get::<Player>(p)).and_then(|p| p.owner);
            let ch = crate::conn::chat_say::Channel::of(call.i[0]);
            if let (Some(p), Some(conn), Some(ch)) = (player, conn, ch) {
                crate::conn::chat_say::say_impl_unrouted(world, conn, p, ch, &call.s[0]);
            }
        }
        Site::ChatBroadcast => {
            let [message, username, color] = &call.s;
            crate::conn::chat::broadcast_unrouted(world, message, username, color, call.i[0] as u64);
        }
        // A plugin's own say: vanilla's body, `sayImpl(Global, arg)` (routed).
        Site::ChatSay => {
            let player = entity(world, call.other);
            let conn = player.and_then(|p| world.get::<Player>(p)).and_then(|p| p.owner);
            if let (Some(p), Some(conn)) = (player, conn) {
                crate::conn::chat_say::say_impl(world, conn, p, crate::conn::chat_say::Channel::Global, &call.s[0]);
            }
        }
        Site::ChatBroadcastPlayerAction => crate::conn::chat::player_action_unrouted(world, entity(world, call.other), &call.s[0], None),
        Site::ChatBroadcastPlayerAction2 => {
            let b = entity(world, call.i[0] as u64);
            crate::conn::chat::player_action_unrouted(world, entity(world, call.other), &call.s[0], Some((b, &call.s[1])));
        }
        Site::SaveRestoreDoAutomatedSave => return yes(crate::persist::do_automated_save_unrouted(world)),
        Site::SaveRestoreLoad => return yes(world.get_resource::<crate::persist::Persist>().is_some_and(|p| p.loaded)),
        _ => {}
    }
    0.0
}
