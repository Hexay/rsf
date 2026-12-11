//! ComputerStation's RPCs (no guards beyond `[RPC_Server]`): bookmarks, start and stop viewing.

use bevy_ecs::prelude::*;
use rsf_plugins::Hook;

use super::computer::{self, Station};
use crate::plugins::interact_hooks::bookmark;
use super::{Timer, cctv_view, timer};
use crate::base::flags::RESERVED2;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::deployable::signs::access::is_admin;
use crate::entity::rpc_server::RpcError;
use crate::entity::secondary as groups;
use crate::vehicle::mount::mounted_on;

/// `IsPlayerAtStation`
fn at_station(world: &World, rpc: &Rpc) -> bool {
    world.get::<Station>(rpc.target).is_some() && mounted_on(world, rpc.target) == Some(rpc.player)
}

/// port: ComputerStation.BeginControllingBookmark — a bookmarked camera the player may control:
/// the old one released, its group the viewer's secondary one, `Reserved2` = full control, an
/// immediate update, the bookmarks, `ControlCheck` every frame.
#[crate::probe::hit]
pub fn begin_controlling_bookmark(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !at_station(world, rpc) {
        return Ok(());
    }
    let text = rpc.read().string().or_kick(rpc)?;
    let marked = world.get::<Station>(rpc.target).is_some_and(|s| s.bookmarks.contains(&text));
    if !rsf_deploy::cctv::valid(&text) || !marked {
        return Ok(());
    }
    let Some(cam) = cctv_view::find(world, &text) else { return Ok(()) };
    let at = |e| crate::entity::bounds::position(world, e).unwrap_or_default();
    if !cctv_view::can_control(world, cam) || crate::math::unity::distance_v(at(rpc.target), at(cam)) >= 10_000.0 {
        return Ok(());
    }
    if bookmark(world, Hook::OnBookmarkControl, rpc.target, Some(rpc.player), &text, Some(cam)) {
        return Ok(());
    }
    let s = world.get::<Station>(rpc.target).cloned().unwrap_or_default();
    if let Some(old) = computer::controlling(world, rpc.target) {
        cctv_view::stop_control(world, old, s.player);
        bookmark(world, Hook::OnBookmarkControlEnded, rpc.target, Some(rpc.player), "", Some(old));
    }
    let g = world.get::<crate::entity::Networkable>(cam).and_then(|n| n.group);
    groups::switch_secondary_group(world, rpc.player, g);
    let user = ctx::userid(world, rpc.player);
    if let Some(mut s) = world.get_mut::<Station>(rpc.target) {
        (s.controlling, s.player) = (Some(cam), user);
    }
    let full = cctv_view::initialize_control(world, cam, user);
    ctx::set_local(world, rpc.target, RESERVED2, full);
    ctx::update_now(world, rpc.target);
    computer::send_bookmarks(world, rpc.target, Some(rpc.player));
    ctx::invoke_repeating(world, rpc.target, timer(Timer::ControlCheck), 0.0, 0.0);
    bookmark(world, Hook::OnBookmarkControlStarted, rpc.target, Some(rpc.player), &text, Some(cam));
    Ok(())
}

/// port: ComputerStation.Server_DisconnectControl
#[crate::probe::hit]
pub fn disconnect_control(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if at_station(world, rpc) {
        computer::stop_control(world, rpc.target, Some(rpc.player));
    }
    Ok(())
}

/// port: ComputerStation.AddBookmark — a deployed station's rider, at most once a second (chat
/// otherwise).
#[crate::probe::hit]
pub fn add_bookmark(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !at_station(world, rpc) || world.get::<Station>(rpc.target).is_none_or(|s| s.is_static) {
        return Ok(());
    }
    let now = crate::sim::real_time(world, ctx::now(world));
    let s = world.get::<Station>(rpc.target).cloned().unwrap_or_default();
    if now < s.next_add {
        crate::conn::chat::chat_add(world, rpc.player, "Slow down...".into());
        return Ok(());
    }
    if s.bookmarks.len() >= 128 {
        crate::conn::chat::chat_add(world, rpc.player, "Too many bookmarks, delete some".into());
        return Ok(());
    }
    if let Some(mut s) = world.get_mut::<Station>(rpc.target) {
        s.next_add = now + 1.0;
    }
    let id = rpc.read().string().or_kick(rpc)?;
    computer::force_add_bookmark(world, rpc.target, &id);
    computer::send_bookmarks(world, rpc.target, Some(rpc.player));
    Ok(())
}

/// port: ComputerStation.DeleteBookmark
#[crate::probe::hit]
pub fn delete_bookmark(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if at_station(world, rpc) && world.get::<Station>(rpc.target).is_some_and(|s| !s.is_static) {
        let id = rpc.read().string().or_kick(rpc)?;
        remove_bookmark(world, rpc.target, &id, Some(rpc.player));
    }
    Ok(())
}

/// port: ComputerStation.AdminForceDeleteBookmark
#[crate::probe::hit]
pub fn admin_delete_bookmark(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if is_admin(world, rpc.player) {
        let id = rpc.read().string().or_kick(rpc)?;
        let rider = mounted_on(world, rpc.target);
        remove_bookmark(world, rpc.target, &id, rider);
    }
    Ok(())
}

/// port: ComputerStation.AdminForceAddBookmark
#[crate::probe::hit]
pub fn admin_add_bookmark(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if is_admin(world, rpc.player) {
        let id = rpc.read().string().or_kick(rpc)?;
        computer::force_add_bookmark(world, rpc.target, &id);
        let rider = mounted_on(world, rpc.target);
        computer::send_bookmarks(world, rpc.target, rider);
    }
    Ok(())
}

/// port: ComputerStation.AdminForceClearBookmarks
#[crate::probe::hit]
pub fn admin_clear_bookmarks(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !is_admin(world, rpc.player) {
        return Ok(());
    }
    if let Some(mut s) = world.get_mut::<Station>(rpc.target) {
        s.bookmarks.clear();
    }
    if let Some(p) = mounted_on(world, rpc.target) {
        computer::send_bookmarks(world, rpc.target, Some(p));
        computer::stop_control(world, rpc.target, Some(p));
    }
    Ok(())
}

/// port: ComputerStation.RemoveBookmark — the rider gets the list; viewing that camera stops.
#[crate::probe::hit]
fn remove_bookmark(world: &mut World, e: Entity, id: &str, rider: Option<Entity>) {
    let Some(mut s) = world.get_mut::<Station>(e) else { return };
    let Some(at) = s.bookmarks.iter().position(|b| b == id).filter(|_| rsf_deploy::cctv::valid(id)) else { return };
    s.bookmarks.remove(at);
    let Some(p) = rider else { return };
    computer::send_bookmarks(world, e, Some(p));
    let viewing = computer::controlling(world, e).and_then(|c| world.get::<super::cctv::Camera>(c)).is_some_and(|c| c.identifier == id);
    if viewing {
        computer::stop_control(world, e, Some(p));
    }
}
