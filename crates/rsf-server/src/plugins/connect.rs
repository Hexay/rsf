//! A connection's Oxide calls: IOnUserApprove, IOnPlayerConnected, OnPlayerDisconnected.

use bevy_ecs::prelude::*;
use rsf_plugins::Caller;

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
