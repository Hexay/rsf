//! Oxide hooks on networking (docs/server/PLUGINS-HOOKS.md). Slots: dotnet/RsfHost/WorldHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::{Limits, Message};

use super::hooks::{call, call_out};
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

/// Whether a plugin takes [`entity_saved`].
pub fn edits_saves() -> bool {
    subscribed(Hook::OnEntitySaved)
}

/// OnEntitySaved(entity, saveInfo) — BaseNetworkable.ToStream after `Save`, before the write, for
/// a connection only (Oxide's IOnEntitySaved skips disk saves); `viewer` = `forConnection`'s
/// player, `msg` the proto (Bytes), replaced by a plugin's edit. Returns whether it was edited.
pub fn entity_saved(world: &mut World, target: Entity, viewer: Entity, msg: &mut ProtoEntity) -> bool {
    if !subscribed(Hook::OnEntitySaved) {
        return false;
    }
    let Ok(before) = msg.to_bytes() else { return false };
    let mut bytes = before.clone();
    call(world, Hook::OnEntitySaved, target, Some(viewer), Args { buffer: Some(&mut bytes), ..Args::default() });
    if bytes == before {
        return false;
    }
    match ProtoEntity::decode(&bytes, Limits::NONE) {
        Ok(m) => *msg = m,
        Err(e) => tracing::warn!("plugins: OnEntitySaved edit dropped: {e}"),
    }
    true
}
