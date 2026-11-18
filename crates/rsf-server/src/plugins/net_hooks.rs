//! Oxide hooks on networking (docs/server/PLUGINS-HOOKS.md). Slots: dotnet/RsfHost/WorldHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::hooks::call_out;
use crate::entity::player::Player;
use crate::entity::save::should_network_to_native;
use crate::entity::saved::LimitNetworking;

/// CanNetworkTo(entity, player) — start of BasePlayer.ShouldNetworkTo for a player (and what it
/// holds: BaseEntity.ShouldNetworkTo defers to the group's owner), else BaseNetworkable's once
/// BaseEntity's `limitNetworking` check passed. A `bool` answers; None: ask our port.
pub fn can_network_to(world: &mut World, target: Entity, viewer: Entity) -> Option<bool> {
    if !subscribed(Hook::CanNetworkTo) {
        return None;
    }
    let player = world.get::<Player>(target).is_some();
    if !player && world.get::<LimitNetworking>(target).is_some() && !should_network_to_native(world, target, viewer) {
        return None;
    }
    let target = crate::entity::held::owner_player(world, target).unwrap_or(target);
    call_out(world, Hook::CanNetworkTo, target, Some(viewer), Args::default()).1
}
