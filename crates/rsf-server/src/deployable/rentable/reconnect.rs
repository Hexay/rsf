//! `PlayerState.toastOnReconnect`: what an absent player is told once they are back. Only a closed shop records one.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::ReconnectToast;

use super::{Timer, close::SHOP_CLOSED, timer};
use crate::deployable::ctx;
use crate::persist::player_states;

/// port: BasePlayer.RecordToastToPlayOnReconnect
#[crate::probe::hit]
pub fn record_toast(world: &mut World, userid: u64, style: i32, token: &str) {
    if crate::admin::find_by_id(world, userid).is_some() {
        return;
    }
    let toast = ReconnectToast { phrase: Some(token.to_owned()), r#type: style, ..Default::default() };
    player_states::with(world, userid, |s| s.toast_on_reconnect.push(toast));
    player_states::save(world, userid);
}

/// `EnterGame`'s last step.
pub fn on_enter_game(world: &mut World, player: Entity) {
    let user = ctx::userid(world, player);
    if player_states::with(world, user, |s| !s.toast_on_reconnect.is_empty()) == Some(true) {
        ctx::invoke(world, player, timer(Timer::ProcessReconnectToast), 2.0);
    }
}

/// port: BasePlayer.ProcessReconnectToast
// TODO(exact): the text comes from the server's english.json by token; ours knows the shop's phrase only.
#[crate::probe::hit]
pub fn process_reconnect_toast(world: &mut World, player: Entity) {
    let user = ctx::userid(world, player);
    let next = player_states::with(world, user, |s| {
        let toasts = &mut s.toast_on_reconnect;
        (!toasts.is_empty()).then(|| (toasts.remove(0), !toasts.is_empty()))
    });
    let Some((toast, more)) = next.flatten() else { return };
    let token = toast.phrase.unwrap_or_default();
    let english = if token == SHOP_CLOSED.0 { SHOP_CLOSED.1 } else { &token };
    crate::base::toast(world, player, toast.r#type, (&token, english));
    if more {
        ctx::invoke(world, player, timer(Timer::ProcessReconnectToast), 10.0);
    }
}
