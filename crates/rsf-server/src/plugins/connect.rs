//! A connection's Oxide calls: IOnUserApprove, IOnPlayerConnected, OnPlayerDisconnected.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Caller, Hook};

use super::{effects, player_identity, with_host};
use crate::entity::player::Player;
use crate::net::ConnId;

/// The IOnUserApprove call in ConnectionAuth.OnNewConnection, after the auth level is set.
/// `Some` = a plugin refused the connection: the reason it passed to `ConnectionAuth.Reject`,
/// empty when it gave none (vanilla then leaves the connection unauthorised).
pub fn user_approve(world: &mut World, conn: ConnId) -> Option<String> {
    super::host_up(world)?;
    let c = crate::conn::connection(world, conn)?;
    let (name, addr) = (c.user.username.clone(), c.addr.to_string());
    let who = Caller { user_id: c.user.userid, user_name: &name, auth_level: c.auth_level as i32, source: rsf_plugins::SOURCE_CLIENT };
    let (refused, mut fx) = with_host(world, |h| h.user_approve(&who, &addr))?;
    let reason = refused.then(|| std::mem::take(&mut fx.replies).into_iter().next().unwrap_or_default());
    effects::apply(world, fx);
    reason
}

/// OnClientAuth(connection) — ServerMgr.OnGiveUserInformation, the user read, before the
/// protocol checks. RustCore strips rich-text tags from `username` there: Bytes carries it back.
pub fn client_auth(world: &mut World, conn: ConnId) {
    if !rsf_plugins::subscribed(Hook::OnClientAuth) {
        return;
    }
    let Some(c) = crate::conn::connection(world, conn) else { return };
    let (id, addr, mut name) = (c.user.userid, c.addr.to_string(), c.user.username.clone().into_bytes());
    let ent = rsf_plugins::EntityInfo::default();
    let args = Args { value: id, text: &addr, buffer: Some(&mut name), ..Args::default() };
    let Some(out) = with_host(world, |h| h.entity_hook(Hook::OnClientAuth, &ent, args)) else { return };
    effects::apply(world, out.fx);
    if let (Ok(n), Some(mut c)) = (String::from_utf8(name), crate::conn::connection_mut(world, conn)) {
        c.user.username = n;
    }
}

/// OnPlayerSetInfo(connection, key, value) — ServerMgr.ClientReady, each client info before its
/// `info.Set`.
pub fn set_info(world: &mut World, conn: ConnId, key: &str, value: &str) {
    if !rsf_plugins::subscribed(Hook::OnPlayerSetInfo) {
        return;
    }
    let Some(id) = crate::conn::connection(world, conn).map(|c| c.user.userid) else { return };
    let ent = rsf_plugins::EntityInfo::default();
    let args = Args { value: id, text: key, bytes: value.as_bytes(), ..Args::default() };
    if let Some(out) = with_host(world, |h| h.entity_hook(Hook::OnPlayerSetInfo, &ent, args)) {
        effects::apply(world, out.fx);
    }
}

/// The IOnPlayerConnected call at the end of BasePlayer.PlayerInit.
pub fn player_connected(world: &mut World, player: Entity) {
    let Some((user_id, name, auth)) = player_identity(world, player) else { return };
    let addr = world
        .get::<Player>(player)
        .and_then(|p| p.owner)
        .and_then(|c| crate::conn::connection(world, c))
        .map(|c| c.addr.to_string())
        .unwrap_or_default();
    let who = Caller { user_id, user_name: &name, auth_level: auth, source: rsf_plugins::SOURCE_CLIENT };
    if let Some(fx) = with_host(world, |h| h.player_connected(&who, &addr)) {
        effects::apply(world, fx);
    }
}

/// The OnPlayerDisconnected call at the start of BasePlayer.OnDisconnected.
pub fn player_disconnected(world: &mut World, player: Entity, reason: &str) {
    let Some((user_id, name, auth)) = player_identity(world, player) else { return };
    let who = Caller { user_id, user_name: &name, auth_level: auth, source: rsf_plugins::SOURCE_CLIENT };
    if let Some(fx) = with_host(world, |h| h.player_disconnected(&who, reason)) {
        effects::apply(world, fx);
    }
}
