//! Oxide/uMod plugins (`+rsf.plugins <dir>`): rsf-plugins' managed host, booted on the sim
//! thread's first step. Off by default: without the flag there is no `Plugins` resource and every
//! entry point here returns at its first lookup. docs/server/PLUGINS.md.

mod effects;

use std::path::PathBuf;

use bevy_ecs::prelude::*;
use rsf_plugins::{Caller, PluginHost, Settings};

use crate::console::Source;
use crate::entity::player::Player;
use crate::sim::SimTime;

/// The host build for the staging build: `task plugins:build`.
pub const DEFAULT_PLUGIN_HOST: &str = "out/plugins/26139947";

#[derive(Debug, Clone)]
pub struct PluginConvars {
    /// `rsf.plugins`: Oxide's root (plugins/, config/, data/, lang/, logs/); None = off.
    pub dir: Option<PathBuf>,
    /// `rsf.pluginhost`: the built managed host.
    pub host: PathBuf,
}

impl Default for PluginConvars {
    fn default() -> Self {
        Self { dir: None, host: PathBuf::from(DEFAULT_PLUGIN_HOST) }
    }
}

impl PluginConvars {
    pub fn owns(name: &str) -> bool {
        matches!(name, "rsf.plugins" | "rsf.pluginhost")
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "rsf.plugins" => self.dir = Some(value.into()),
            "rsf.pluginhost" => self.host = value.into(),
            _ => return Err(format!("not a plugin setting: {name}")),
        }
        Ok(())
    }
}

#[derive(Resource)]
struct Plugins {
    settings: Option<Settings>,
    host: Option<PluginHost>,
}

// SAFETY: the host is only reached through exclusive `&mut World` access (never from a system),
// so one thread at a time calls it; CoreCLR attaches whichever thread calls.
unsafe impl Send for Plugins {}
// SAFETY: as Send — no `&Plugins` is used to call into the host.
unsafe impl Sync for Plugins {}

/// Registers the host when `rsf.plugins` is set; it boots on the first step.
pub fn install(world: &mut World, cfg: &crate::config::ServerConfig) {
    let Some(root) = &cfg.plugins.dir else { return };
    let info = [
        ("server.hostname", cfg.hostname.clone()),
        ("server.ip", cfg.bind.ip().to_string()),
        ("server.port", cfg.bind.port().to_string()),
        ("server.maxplayers", cfg.max_players.to_string()),
        ("server.identity", cfg.identity.clone()),
        ("rsf.truth", absolute(&cfg.truth)),
    ];
    let settings = Settings {
        root: root.clone(),
        host_dir: cfg.plugins.host.clone(),
        server_name: cfg.hostname.clone(),
        info: info.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
    };
    world.insert_resource(Plugins { settings: Some(settings), host: None });
}

/// End of every step: boot (then OnServerInitialized) on the first, then Oxide's frame.
pub fn frame(world: &mut World) {
    let Some(mut p) = world.get_resource_mut::<Plugins>() else { return };
    let mut boot_fx = Vec::new();
    if let Some(s) = p.settings.take() {
        match PluginHost::start(&s) {
            Ok((mut host, fx)) => {
                boot_fx.push(fx);
                boot_fx.push(host.server_initialized());
                p.host = Some(host);
            }
            Err(e) => tracing::error!("plugins: {e}; running without plugins"),
        }
    }
    let now = world.resource::<SimTime>().now.as_secs_f64();
    let fx = with_host(world, |h| h.frame(now));
    for fx in boot_fx.into_iter().chain(fx) {
        effects::apply(world, fx);
    }
}

/// A console line, before the built-in commands; `Some(reply)` when a plugin took it.
pub fn console(world: &mut World, source: &Source, line: &str) -> Option<String> {
    world.get_resource::<Plugins>()?.host.as_ref()?;
    let (user_id, name, auth, kind) = match source {
        Source::Server => (0, String::new(), 2, rsf_plugins::SOURCE_SERVER),
        Source::Rcon { name, .. } => (0, name.clone(), 2, rsf_plugins::SOURCE_RCON),
        Source::Client(c) => {
            let c = crate::conn::connection(world, *c)?;
            (c.user.userid, c.user.username.clone(), c.auth_level as i32, rsf_plugins::SOURCE_CLIENT)
        }
    };
    let who = Caller { user_id, user_name: &name, auth_level: auth, source: kind };
    let fx = with_host(world, |h| h.console(line, &who)).flatten()?;
    Some(effects::apply(world, fx))
}

/// port: the IOnPlayerChat call Oxide patches into ConVar.Chat.sayAs — true when the line must not
/// be broadcast (a `/command`, or a plugin returned a bool).
pub fn chat(world: &mut World, player: Entity, text: &str, channel: i32) -> bool {
    let Some((user_id, name, auth)) = player_identity(world, player) else { return false };
    let who = Caller { user_id, user_name: &name, auth_level: auth, source: rsf_plugins::SOURCE_CLIENT };
    match with_host(world, |h| h.chat(text, &who, channel)).flatten() {
        Some(fx) => {
            effects::apply(world, fx);
            true
        }
        None => false,
    }
}

/// port: the IOnPlayerConnected call at the end of BasePlayer.PlayerInit.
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

/// port: the OnPlayerDisconnected call at the start of BasePlayer.OnDisconnected.
pub fn player_disconnected(world: &mut World, player: Entity, reason: &str) {
    let Some((user_id, name, auth)) = player_identity(world, player) else { return };
    let who = Caller { user_id, user_name: &name, auth_level: auth, source: rsf_plugins::SOURCE_CLIENT };
    if let Some(fx) = with_host(world, |h| h.player_disconnected(&who, reason)) {
        effects::apply(world, fx);
    }
}

/// (user id, name, auth level) when the host runs and `player` is a player.
fn player_identity(world: &World, player: Entity) -> Option<(u64, String, i32)> {
    world.get_resource::<Plugins>()?.host.as_ref()?;
    let p = world.get::<Player>(player)?;
    let auth = p.owner.and_then(|c| crate::conn::connection(world, c)).map_or(0, |c| c.auth_level as i32);
    Some((p.userid, p.name.clone(), auth))
}

/// OnServerSave.
pub fn server_save(world: &mut World) {
    if let Some(fx) = with_host(world, PluginHost::server_save) {
        effects::apply(world, fx);
    }
}

/// OnServerShutdown, then every plugin unloads.
pub fn shutdown(world: &mut World) {
    if let Some(fx) = with_host(world, PluginHost::shutdown) {
        effects::apply(world, fx);
    }
    if let Some(mut p) = world.get_resource_mut::<Plugins>() {
        p.host = None;
    }
}

fn absolute(p: &std::path::Path) -> String {
    std::path::absolute(p).unwrap_or_else(|_| p.to_owned()).to_string_lossy().into_owned()
}

fn with_host<R>(world: &mut World, f: impl FnOnce(&mut PluginHost) -> R) -> Option<R> {
    world.get_resource_mut::<Plugins>()?.host.as_mut().map(f)
}
