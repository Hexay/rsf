//! BasePlayer's network-cache, spectator and network-to predicates (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::player::Player;
use super::player_flags::is_spectating;
use crate::net::ConnId;

/// `BasePlayer.InjureState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjureState {
    Normal,
    Crawling,
    Incapacitated,
    Dead,
}

impl crate::probe::ProbeArg for InjureState {
    fn probe_v(&self) -> crate::probe::V {
        crate::probe::V::Int(*self as i64)
    }
}

/// port: BasePlayer.GetInjureState
#[crate::probe::hit]
pub fn get_injure_state(world: &World, player: Entity) -> InjureState {
    if crate::combat::state::is_dead(world, player) {
        return InjureState::Dead;
    }
    if super::player_flags::is_incapacitated(world, player) {
        return InjureState::Incapacitated;
    }
    if crate::combat::wounded::is_crawling(world, player) {
        return InjureState::Crawling;
    }
    InjureState::Normal
}

/// port: BasePlayer.get_IsBeingSpectated — `net.SubStrategy is SpectatedSubStrategy`.
#[crate::probe::hit]
pub fn is_being_spectated(_world: &World, _player: Entity) -> bool {
    // TODO(exact): needs SpectatedSubStrategy (ours models no spectators).
    false
}

/// port: BasePlayer.GetSpectators
#[crate::probe::hit]
pub fn get_spectators(world: &World, player: Entity) -> Vec<Entity> {
    // TODO(exact): spectated, needs SpectatedSubStrategy.GetSpectators; empty either way here.
    let _ = is_being_spectated(world, player);
    Vec::new()
}

/// port: BasePlayer.IsBeingSpectatedBy
#[crate::probe::hit]
pub fn is_being_spectated_by(world: &World, player: Entity, connection: ConnId) -> bool {
    get_spectators(world, player).into_iter().any(|s| world.get::<Player>(s).and_then(|p| p.owner) == Some(connection))
}

/// port: BasePlayer.CanUseNetworkCache
#[crate::probe::hit]
pub fn can_use_network_cache(world: &World, player: Entity, connection: ConnId) -> bool {
    if world.get::<super::Networkable>(player).is_none() {
        return true;
    }
    if crate::conn::connection(world, connection).is_some_and(|c| c.auth_level != 0) {
        return false;
    }
    // TODO(exact): ConVar.AntiHack.hotbar_network_mode (default 0) isn't in ours' config.
    let hotbar_network_mode = 0;
    if hotbar_network_mode == 1 && is_being_spectated_by(world, player, connection) {
        return false;
    }
    world.get::<Player>(player).and_then(|p| p.owner) != Some(connection)
}

/// port: BasePlayer.LeaveVisibility — `ServerMgr.OnLeaveVisibility(net.connection, group)`.
#[crate::probe::hit]
pub fn leave_visibility(world: &mut World, player: Entity, group: u32) {
    let Some(conn) = world.get::<Player>(player).and_then(|p| p.owner) else { return };
    super::groups::leave_visibility(&mut world.resource_mut::<crate::net::Outbox>(), conn, group);
}

/// port: BasePlayer.OnNetworkGroupEnter
#[crate::probe::hit]
pub fn on_network_group_enter(world: &mut World, player: Entity, group: u32) {
    // TODO(exact): needs BaseNetworkable.OnNetworkGroupEnter (the base part).
    super::groups::enter_visibility(world, player, group);
}

/// port: BasePlayer.OnNetworkGroupLeave
#[crate::probe::hit]
pub fn on_network_group_leave(world: &mut World, player: Entity, group: u32) {
    // TODO(exact): needs BaseNetworkable.OnNetworkGroupLeave (the base part).
    leave_visibility(world, player, group);
}

/// port: BasePlayer.CustomShouldNetworkTo
#[crate::probe::hit]
pub fn custom_should_network_to(world: &World, from: Entity, to: Entity) -> bool {
    if is_spectating(world, from) {
        return false;
    }
    // TODO(exact): `isInvisible` (→ `to.IsSpectating()`) and `limitNetworking` (only to its parent) aren't modelled.
    // `ShouldInheritNetworkGroup()` is false for BasePlayer: the parent's ShouldNetworkTo never decides.
    let _ = (to, super::player_flags::should_inherit_network_group());
    true
}
