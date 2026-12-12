//! `BaseGameMode`'s active-mode singleton (BaseGameMode.cs:791-862). Vanilla servers here run no
//! game mode; the resource is absent until one spawns. Breadth pass: unwired.

use bevy_ecs::prelude::*;

/// `BaseGameMode.svActiveGameMode`: the entity and its `prefabID`.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveGameMode {
    pub entity: Entity,
    pub prefab_id: u32,
}

/// port: BaseGameMode.GetActiveGameMode — `serverside` is ignored on the server.
#[crate::probe::hit]
pub fn get_active_game_mode(world: &World, _serverside: bool) -> Option<ActiveGameMode> {
    world.get_resource::<ActiveGameMode>().copied()
}

/// port: BaseGameMode.GetActiveGameModeId — 0 without one.
#[crate::probe::hit]
pub fn get_active_game_mode_id(world: &World, serverside: bool) -> u32 {
    get_active_game_mode(world, serverside).map_or(0, |g| g.prefab_id)
}

/// port: BaseGameMode.TryGetActiveGameMode
#[crate::probe::hit]
pub fn try_get_active_game_mode(world: &World, serverside: bool) -> Option<ActiveGameMode> {
    get_active_game_mode(world, serverside)
}

/// What `BaseGameMode.CreateGameMode` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateGameMode {
    /// The old mode to `ShutdownGame` + `Kill` (the active one is cleared).
    pub shutdown: Option<Entity>,
    /// The prefab to create and spawn; `None` = "No Gamemode." (`GameModeChanged(null)`).
    pub spawn_prefab: Option<String>,
}

/// port: BaseGameMode.CreateGameMode — `server.gamemode` unless overridden.
#[crate::probe::hit]
pub fn create_game_mode(world: &mut World, server_gamemode: &str, override_mode: &str) -> CreateGameMode {
    let shutdown = world.remove_resource::<ActiveGameMode>().map(|g| g.entity);
    tracing::info!("Gamemode Convar :{server_gamemode}");
    let text = if override_mode.is_empty() { server_gamemode } else { override_mode };
    if text.is_empty() {
        tracing::info!("No Gamemode.");
        return CreateGameMode { shutdown, spawn_prefab: None };
    }
    CreateGameMode { shutdown, spawn_prefab: Some(format!("assets/prefabs/gamemodes/{text}.prefab")) }
}
