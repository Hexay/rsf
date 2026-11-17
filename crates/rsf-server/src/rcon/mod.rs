//! WebRCON (`Facepunch.RCon` + `Facepunch.Rcon.Listener`): a websocket listener on the net thread
//! whose commands run on the sim as [`crate::console::Source::Rcon`], replies and console output
//! streamed back as JSON. research/17-auth-users-moderation.md §6; docs/server/ADMIN.md § RCON.

pub mod bans;
pub mod commands;
pub mod hub;
pub mod listener;
pub mod log;
pub mod wire;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;

use bevy_ecs::prelude::*;

pub use wire::{ChatEntry, Command, LogType, Response};

use crate::console::Source;
use hub::Hub;
use listener::{Deliver, Listener};

/// The `rcon.*` settings, from the command line only (vanilla reads them at `RCon.Initialize`).
/// `Debug` leaves the password out.
#[derive(Clone)]
pub struct RconConvars {
    /// `rcon.port`; 0 = `server.port` (TCP on the game's UDP port number).
    pub port: u16,
    /// `rcon.ip`; empty or unparsable = every interface.
    pub ip: String,
    /// `rcon.web` (true); false = legacy Source RCON.
    pub web: bool,
    /// `rcon.print`: log each command as it arrives.
    pub print: bool,
    /// `+rcon.password`: never a console variable.
    pub password: String,
    /// `rcon.maxconnections` (500) / `rcon.maxconnectionsperip` (5); -1 = no limit.
    pub max_connections: i32,
    pub max_connections_per_ip: i32,
}

impl Default for RconConvars {
    fn default() -> Self {
        Self {
            port: 0,
            ip: String::new(),
            web: true,
            print: false,
            password: String::new(),
            max_connections: 500,
            max_connections_per_ip: 5,
        }
    }
}

impl std::fmt::Debug for RconConvars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RconConvars")
            .field("port", &self.port)
            .field("ip", &self.ip)
            .field("web", &self.web)
            .field("print", &self.print)
            .field("max_connections", &self.max_connections)
            .field("max_connections_per_ip", &self.max_connections_per_ip)
            .finish_non_exhaustive()
    }
}

impl RconConvars {
    pub fn owns(name: &str) -> bool {
        matches!(
            name,
            "rcon.port" | "rcon.ip" | "rcon.web" | "rcon.print" | "rcon.password"
                | "rcon.maxconnections" | "rcon.maxconnectionsperip"
        )
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let flag = || crate::config::parse_bool(value).ok_or_else(|| "not a bool".to_owned());
        let int = || value.parse::<i32>().map_err(|e| e.to_string());
        match name {
            "rcon.port" => self.port = value.parse().map_err(|e| format!("{e}"))?,
            "rcon.ip" => self.ip = value.to_owned(),
            "rcon.web" => self.web = flag()?,
            "rcon.print" => self.print = flag()?,
            "rcon.password" => self.password = value.to_owned(),
            "rcon.maxconnections" => self.max_connections = int()?,
            "rcon.maxconnectionsperip" => self.max_connections_per_ip = int()?,
            _ => return Err("unknown rcon setting".into()),
        }
        Ok(())
    }
}

/// The running listener, seen from the sim (`RCon.listenerNew`).
#[derive(Resource, Clone)]
pub struct Rcon {
    pub hub: Arc<Hub>,
    pub print: bool,
}

/// port: RCon.Initialize's password checks — a short one only warns; empty or a well-known one
/// keeps RCON off.
#[crate::probe::hit]
pub fn password_allowed(password: &str) -> bool {
    if password.chars().count() < 8 {
        tracing::info!(
            "\n**  RCON password length is very insecure.  **\n**  Support for passwords less than 8 characters may be removed in the future.  **"
        );
    }
    let weak = ["changeme", "abc123", "qwerty", "qwerty123", "123456", "000000", "password123", "password", ""];
    if weak.contains(&password.to_lowercase().as_str()) {
        tracing::info!("\n**  RCON password is very insecure, RCON is disabled.  **");
        return false;
    }
    true
}

/// port: RCon.Initialize — binds the websocket port and loads `<cfg dir>/rcon-bans.cfg`. `None`
/// leaves RCON off: refused password, `rcon.web false`, or the port taken.
#[crate::probe::hit]
pub fn start(
    cfg: &RconConvars,
    server: SocketAddr,
    cfg_dir: Option<&Path>,
    deliver: Deliver,
) -> Option<(std::net::TcpListener, Listener, Rcon)> {
    if !password_allowed(&cfg.password) {
        return None;
    }
    if !cfg.web {
        // TODO: legacy Source RCON (`RCon.RConListener`, rcon.web false).
        tracing::warn!("rcon.web false: legacy Source RCON is not implemented; RCON is off");
        return None;
    }
    let ip = cfg.ip.parse().unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    let port = if cfg.port == 0 { server.port() } else { cfg.port };
    let socket = std::net::TcpListener::bind((ip, port)).and_then(|s| s.set_nonblocking(true).map(|()| s));
    let socket = match socket {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("Couldn't start RCON Listener: {e}");
            return None;
        }
    };
    let bound = socket.local_addr().map_or(port, |a| a.port());
    let bans = bans::Bans::load(cfg_dir.map(|d| d.join("rcon-bans.cfg")));
    let hub = Hub::new(bans);
    log::register(&hub);
    tracing::info!("WebSocket RCON Started on {}:{bound}", cfg.ip);
    let listener = Listener {
        hub: hub.clone(),
        password: cfg.password.clone(),
        max_connections: cfg.max_connections,
        max_per_ip: cfg.max_connections_per_ip,
        deliver,
    };
    Some((socket, listener, Rcon { hub, print: cfg.print }))
}

/// port: RCon.OnCommand — runs with full rights; the reply and everything logged meanwhile go to
/// the sender with its Identifier. An unknown command gets no reply (`Option.Quiet`).
#[crate::probe::hit]
pub fn run_command(world: &mut World, cmd: &Command) {
    let Some(rcon) = world.get_resource::<Rcon>().cloned() else {
        return;
    };
    if crate::plugins::server_hooks::rcon_message(world, cmd) {
        return;
    }
    if rcon.print {
        log::quiet(|| tracing::info!("[rcon] {}: {}", cmd.ip, cmd.message));
    }
    let source = Source::Rcon {
        conn: cmd.conn,
        ip: cmd.ip,
        name: cmd.name.clone(),
    };
    log::replying_to(&rcon.hub, cmd.conn, cmd.identifier, || {
        if let Some(reply) = crate::console::run(world, &source, &cmd.message) {
            log::console_line(&reply, LogType::Generic);
        }
    });
}

/// `Chat.Record`'s `RCon.Broadcast(Chat, entry)`; `entry` gets `Epoch.Current` and is only built
/// while RCON runs.
pub fn chat(world: &World, entry: impl FnOnce(i64) -> ChatEntry) {
    if let Some(rcon) = world.get_resource::<Rcon>() {
        let json = serde_json::to_string_pretty(&entry(crate::users::now(world))).unwrap_or_default();
        log::broadcast(&rcon.hub, LogType::Chat, &json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weak_or_empty_passwords_disable_rcon() {
        for p in ["", "changeme", "PASSWORD", "123456"] {
            assert!(!password_allowed(p), "{p}");
        }
        assert!(password_allowed("short"));
        assert!(password_allowed("a-long-password"));
    }
}
