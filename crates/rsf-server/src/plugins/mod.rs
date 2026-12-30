//! Oxide/uMod plugins (`+rsf.plugins <dir>`): rsf-plugins' managed host, booted on the sim
//! thread's first step. Off by default: without the flag there is no `Plugins` resource and every
//! entry point here returns at its first lookup. docs/server/PLUGINS.md.

pub mod action_hooks;
pub mod player_hooks;
pub mod spawn_hooks;
pub mod team_hooks;
mod calls;
pub mod combat_hooks;
mod connect;
pub mod device_hooks;
pub mod effects;
pub mod event_hooks;
pub mod guard_hooks;
pub mod hooks;
pub mod interact_hooks;
pub mod item_hooks;
mod net;
pub mod net_hooks;
mod queries;
pub mod route;
pub mod route_entity;
mod route_gate;
pub mod route_server;
pub mod server_hooks;
pub mod stack_hooks;
pub mod trigger_hooks;
pub mod zone_hooks;
mod view;
pub mod world_hooks;
mod writes;

use std::path::PathBuf;

use bevy_ecs::prelude::*;
use rsf_plugins::{Caller, Effects, PluginHost, Settings};

use crate::console::Source;
use crate::entity::player::Player;
use crate::sim::SimTime;

pub use connect::{client_auth, player_connected, player_disconnected, set_info, user_approve};
pub use net::{COMMUNITY_PREFAB, find_community};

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
    /// Booted; OnServerInitialized is due at the next `frame`.
    initialize: bool,
    /// Taken out for the length of a call (`with_host`).
    host: Option<PluginHost>,
    /// Entity hooks' effects, applied by the next `frame`.
    queued: Vec<Effects>,
    /// Spawned, OnEntitySpawned not yet fired (`hooks::entity_spawned`).
    spawned: Vec<Entity>,
    /// Why the host did not start (tests skip on another branch's ABI in the shared out/plugins).
    boot_error: Option<String>,
    /// Oxide's root: the shutdown writes the host's report to `logs/rsf-report.json`.
    root: PathBuf,
}

/// Why the plugin host failed to boot, if it did.
pub fn boot_error(world: &World) -> Option<&str> {
    world.get_resource::<Plugins>()?.boot_error.as_deref()
}

// SAFETY: the host is only reached through exclusive `&mut World` access (never from a system),
// so one thread at a time calls it; CoreCLR attaches whichever thread calls.
unsafe impl Send for Plugins {}
// SAFETY: as Send — no `&Plugins` is used to call into the host.
unsafe impl Sync for Plugins {}

/// Registers the host when `rsf.plugins` is set; [`boot`] starts it.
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
    let root = root.clone();
    world.insert_resource(Plugins { settings: Some(settings), initialize: false, host: None, queued: Vec::new(), spawned: Vec::new(), boot_error: None, root });
}

/// Starts the host (the plugins' Init/Loaded) once the save and the map's entities are in, before
/// the startup's populations, spawn groups and NPCs: Oxide loads before SaveRestore.Load, so those
/// spawns and loot fills reach the plugins. Their effects and OnServerInitialized wait for `frame`.
pub fn boot(world: &mut World) {
    let Some(s) = world.get_resource_mut::<Plugins>().and_then(|mut p| p.settings.take()) else { return };
    let fx = start(world, s);
    let mut p = world.resource_mut::<Plugins>();
    p.queued.extend(fx);
    p.initialize = p.host.is_some();
}

/// End of every step: OnServerInitialized on the first, the step's unfired spawns, then Oxide's
/// frame; the entity hooks' queued effects apply here.
pub fn frame(world: &mut World) {
    let Some(mut p) = world.get_resource_mut::<Plugins>() else { return };
    let mut fx = Vec::new();
    if std::mem::take(&mut p.initialize) {
        fx = std::mem::take(&mut p.queued);
        net::ensure_community(world);
        fx.extend(with_host(world, PluginHost::server_initialized));
        // plugin-load soak --once waits for this exact text (soak::INITIALIZED)
        tracing::info!("plugins: OnServerInitialized called");
    }
    hooks::flush_spawned(world);
    item_hooks::fire_container_moves(world);
    world_hooks::tick(world);
    server_hooks::server_information(world);
    let now = world.resource::<SimTime>().now.as_secs_f64();
    let frame_fx = with_host(world, |h| h.frame(now));
    fx.append(&mut world.resource_mut::<Plugins>().queued);
    for fx in fx.into_iter().chain(frame_fx) {
        effects::apply(world, fx);
    }
}

/// After each inbound message: OnItemAdded/RemovedFromContainer for the moves its handler made
/// (the rest, from timers and ticks, at `frame`).
pub fn after_message(world: &mut World) {
    item_hooks::fire_container_moves(world);
}

fn start(world: &mut World, mut s: Settings) -> Vec<Effects> {
    s.info.push(("rsf.community".into(), net::community_for_host(world).to_string()));
    if let Some(w) = world.get_resource::<crate::world::WorldInfo>() {
        s.info.push(("rsf.world".into(), format!("{}.{}", w.size, w.seed)));
    }
    match rsf_plugins::with_view(&mut view::View(world), || PluginHost::start(&s)) {
        Ok((host, fx)) => {
            world.resource_mut::<Plugins>().host = Some(host);
            server_hooks::terrain_initialized(world);
            route_server::boot_load(world);
            hooks::spawned_before_boot(world);
            vec![fx]
        }
        Err(e) => {
            tracing::error!("plugins: {e}; running without plugins");
            world.resource_mut::<Plugins>().boot_error = Some(e);
            Vec::new()
        }
    }
}

/// A console line, before the built-in commands; `Some(reply)` when a plugin took it.
pub fn console(world: &mut World, source: &Source, line: &str) -> Option<String> {
    host_up(world)?;
    let (user_id, name, auth, kind) = match source {
        Source::Server | Source::CommandBlock => (0, String::new(), 2, rsf_plugins::SOURCE_SERVER),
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

/// The IOnPlayerChat call Oxide patches into ConVar.Chat.sayAs — true when the line must not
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

/// (user id, name, auth level) when the host runs and `player` is a player.
fn player_identity(world: &World, player: Entity) -> Option<(u64, String, i32)> {
    host_up(world)?;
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
    write_report(world);
    if let Some(fx) = with_host(world, PluginHost::shutdown) {
        effects::apply(world, fx);
    }
    if let Some(mut p) = world.get_resource_mut::<Plugins>() {
        p.host = None;
    }
}

/// The host's report (stand-in members hit, error lines) for `plugin-load soak`.
fn write_report(world: &mut World) {
    let Some(report) = with_host(world, PluginHost::report).flatten() else { return };
    let path = world.resource::<Plugins>().root.join("logs").join("rsf-report.json");
    if let Err(e) = std::fs::write(&path, report) {
        tracing::warn!("plugins: {}: {e}", path.display());
    }
}

fn absolute(p: &std::path::Path) -> String {
    std::path::absolute(p).unwrap_or_else(|_| p.to_owned()).to_string_lossy().into_owned()
}

/// `f` with the world readable by the managed side (`view`). The host is out of `Plugins` while
/// `f` runs, so a call reached from inside it (a re-entrant hook) finds none and is skipped,
/// unless a routed method's own body runs (`PluginHost::lent`).
fn with_host<R>(world: &mut World, f: impl FnOnce(&mut PluginHost) -> R) -> Option<R> {
    let taken = world.get_resource_mut::<Plugins>()?.host.take();
    let lent = taken.is_none();
    let mut host = taken.or_else(PluginHost::lent)?;
    let r = rsf_plugins::with_view(&mut view::View(world), || f(&mut host));
    if let Some(mut p) = world.get_resource_mut::<Plugins>().filter(|_| !lent) {
        p.host = Some(host);
    }
    Some(r)
}

/// The host is up and reachable from here (`with_host`).
fn host_up(world: &World) -> Option<()> {
    let p = world.get_resource::<Plugins>()?;
    (p.host.is_some() || PluginHost::lent().is_some()).then_some(())
}
