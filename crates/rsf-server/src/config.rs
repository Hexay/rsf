//! Server settings, parsed from vanilla-style `+name value` arguments. Defaults are vanilla's
//! (`out/truth/25675327/convars.json`) except where noted.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use bevy_ecs::prelude::Resource;

#[derive(Resource, Debug, Clone)]
pub struct ServerConfig {
    /// `server.ip` + `server.port` (0.0.0.0:28015).
    pub bind: SocketAddr,
    /// `rsf.map`: the `.map` to serve; its file name supplies the seed (`world::map`).
    pub map: PathBuf,
    /// `server.seed`, only used when the map file name carries none.
    pub seed: Option<u32>,
    /// `server.tickrate`: the network send schedule's rate.
    pub tickrate: u32,
    pub hostname: String,
    /// `Application.loadedLevelName` for a procedural map.
    pub level: String,
    pub level_url: String,
    /// `server.leveltransfer`. Vanilla defaults to true; M1 defaults to false (client generates
    /// from seed/size), see docs/design/M1.md.
    pub level_transfer: bool,
    /// `server.playertimeout`: an entered player with no Tick for this long is kicked.
    pub player_timeout: Duration,
    /// `Network.Server.MaxConnectionsPerIP`; raise it for local swarms.
    pub max_connections_per_ip: usize,
    /// `rsf.spawn x,z`: where `FindSpawnPoint` starts its land search.
    pub spawn_hint: (f32, f32),
}

impl ServerConfig {
    pub fn new(map: impl Into<PathBuf>) -> Self {
        Self {
            bind: SocketAddr::from(([0, 0, 0, 0], 28015)),
            map: map.into(),
            seed: None,
            tickrate: 10,
            hostname: "My Untitled Rust Server".into(),
            level: "Procedural Map".into(),
            level_url: String::new(),
            level_transfer: false,
            player_timeout: Duration::from_secs(60),
            max_connections_per_ip: 5,
            spawn_hint: (0.0, 0.0),
        }
    }

    /// Parses `+server.port 28015 +rsf.map out/maps/x.map …`; `rsf.map` is required.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut cfg = Self::new(PathBuf::new());
        let mut ip = cfg.bind.ip();
        let mut port = cfg.bind.port();
        let mut args = args.into_iter();
        while let Some(name) = args.next() {
            let key = name
                .strip_prefix('+')
                .ok_or_else(|| format!("expected +name, got {name}"))?;
            let value = args.next().ok_or_else(|| format!("{name} needs a value"))?;
            let bad = |e: &dyn std::fmt::Display| format!("{name} {value}: {e}");
            match key {
                "server.ip" => ip = value.parse().map_err(|e| bad(&e))?,
                "server.port" => port = value.parse().map_err(|e| bad(&e))?,
                "server.seed" => cfg.seed = Some(value.parse().map_err(|e| bad(&e))?),
                "server.tickrate" => cfg.tickrate = value.parse().map_err(|e| bad(&e))?,
                "server.hostname" => cfg.hostname = value,
                "server.level" => cfg.level = value,
                "server.levelurl" => cfg.level_url = value,
                "server.leveltransfer" => {
                    cfg.level_transfer = parse_bool(&value).ok_or_else(|| bad(&"not a bool"))?
                }
                "server.playertimeout" => {
                    cfg.player_timeout = Duration::from_secs(value.parse().map_err(|e| bad(&e))?)
                }
                "rsf.map" => cfg.map = value.into(),
                "rsf.maxconnectionsperip" => {
                    cfg.max_connections_per_ip = value.parse().map_err(|e| bad(&e))?
                }
                "rsf.spawn" => cfg.spawn_hint = parse_xz(&value).ok_or_else(|| bad(&"want x,z"))?,
                _ => return Err(format!("unknown setting {name}")),
            }
        }
        if cfg.map.as_os_str().is_empty() {
            return Err("+rsf.map <path to .map> is required".into());
        }
        if cfg.tickrate == 0 {
            return Err("server.tickrate must be > 0".into());
        }
        cfg.bind = SocketAddr::new(ip, port);
        Ok(cfg)
    }

    pub fn network_period(&self) -> Duration {
        Duration::from_secs(1) / self.tickrate.max(1)
    }
}

/// ConsoleSystem accepts `1`/`0` as well as `true`/`false`.
fn parse_bool(s: &str) -> Option<bool> {
    match s.to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn parse_xz(s: &str) -> Option<(f32, f32)> {
    let (x, z) = s.split_once(',')?;
    Some((x.trim().parse().ok()?, z.trim().parse().ok()?))
}
