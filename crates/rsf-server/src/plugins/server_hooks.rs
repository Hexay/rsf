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

/// IOnRconMessage(ip, message) — start of the RCON listener's OnMessage (Oxide's OnRconMessage,
/// then OnRconCommand); `text` = the address and the command's JSON, newline-separated. Non-null:
/// the command is dropped.
pub fn rcon_message(world: &mut World, cmd: &crate::rcon::wire::Command) -> bool {
    if !subscribed(Hook::OnRconCommand) && !subscribed(Hook::OnRconMessage) {
        return false;
    }
    let json = serde_json::json!({ "Identifier": cmd.identifier, "Message": cmd.message, "Name": cmd.name });
    let text = format!("{}\n{json}", cmd.ip);
    world_call(world, Hook::OnRconCommand, Args { text: &text, ..Args::default() })
}

/// OnPlayerKicked(player, reason, canReserveSlot) — end of BasePlayer.Kick (ours never reserves).
pub fn player_kicked(world: &mut World, player: Entity, reason: &str) {
    if subscribed(Hook::OnPlayerKicked) {
        call(world, Hook::OnPlayerKicked, player, None, Args { text: reason, ..Args::default() });
    }
}

/// OnClientCommand(connection, command) — ConsoleNetwork.OnClientCommand before the run; the
/// connection is `player`'s (ours ignores commands from a connection without one).
pub fn client_command(world: &mut World, player: Entity, line: &str) -> bool {
    subscribed(Hook::OnClientCommand) && call(world, Hook::OnClientCommand, player, None, Args { text: line, ..Args::default() })
}

/// Sim time of the next ServerMgr.UpdateServerInformation.
#[derive(Resource)]
pub(super) struct NextServerInformation(f64);

/// OnServerInformationUpdated() — end of ServerMgr.UpdateServerInformation:
/// `InvokeRepeating(UpdateServerInformation, 2, 30)` at OpenConnection (StartSteamServer), caught
/// up at each `frame` as `world_hooks::tick`. The Steam keys it sets are not ported.
pub(super) fn server_information(world: &mut World) {
    let now = world.resource::<crate::sim::SimTime>().now.as_secs_f64();
    let mut next = world.get_resource::<NextServerInformation>().map_or(now + 2.0, |n| n.0);
    while next <= now {
        next += 30.0;
        if subscribed(Hook::OnServerInformationUpdated) {
            world_call(world, Hook::OnServerInformationUpdated, Args::default());
        }
    }
    world.insert_resource(NextServerInformation(next));
}
