//! Oxide hooks on server messages and client commands (docs/server/PLUGINS-HOOKS.md). As
//! `hooks`: each starts with its `subscribed` bit; `true` = a plugin returned non-null (the
//! vanilla method returns). Slots: dotnet/RsfHost/InteractHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::hooks::call;
use super::world_hooks::world_call;

/// OnServerMessage(message, username, color, userId) — start of Chat.Broadcast; `text` =
/// message, username and color, newline-separated.
pub fn server_message(world: &mut World, message: &str, username: &str, color: &str, userid: u64) -> bool {
    if !subscribed(Hook::OnServerMessage) {
        return false;
    }
    let text = format!("{message}\n{username}\n{color}");
    world_call(world, Hook::OnServerMessage, Args { value: userid, text: &text, ..Args::default() })
}

/// OnTerrainInitialized() — end of TerrainMeta.PostSetupComponents; the plugins boot after our
/// world is up, so it fires at boot before the save's OnEntitySpawned.
pub(super) fn terrain_initialized(world: &mut World) {
    if subscribed(Hook::OnTerrainInitialized) {
        world_call(world, Hook::OnTerrainInitialized, Args::default());
    }
}

/// OnClientCommand(connection, command) — ConsoleNetwork.OnClientCommand before the run; the
/// connection is `player`'s (ours ignores commands from a connection without one).
pub fn client_command(world: &mut World, player: Entity, line: &str) -> bool {
    subscribed(Hook::OnClientCommand) && call(world, Hook::OnClientCommand, player, None, Args { text: line, ..Args::default() })
}
