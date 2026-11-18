//! Server settings, parsed from vanilla-style `+name value` arguments. Defaults are vanilla's
//! (`out/truth/26139947/convars.json`) except where noted.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy_ecs::prelude::Resource;

/// Per-build data defaults: the staging build's truth dump and bakes (CLAUDE.md "New game build").
pub const DEFAULT_TRUTH: &str = "out/truth/26139947";
pub const DEFAULT_COLLIDERS: &str = "out/physics/26139947/colliders5.bin";
/// `rsf.building`'s default: placebake's output for the staging build.
pub const DEFAULT_BUILDING: &str = "out/building/26139947/placement.json";
/// `rsf.combat`'s default: placebake `--combat-out` for the staging build (docs/server/COMBAT.md).
pub const DEFAULT_COMBAT: &str = "out/combat/26139947/combat.json";
/// placebake `--climate` for the staging build: `Climate.GetTemperature`'s curves (docs/server/METABOLISM.md).
pub const DEFAULT_CLIMATE: &str = "out/climate/26139947/climate.json";

#[derive(Resource, Debug, Clone)]
pub struct ServerConfig {
    /// `server.ip` + `server.port` (0.0.0.0:28015).
    pub bind: SocketAddr,
    /// `rsf.map`: the `.map` to serve; its file name supplies the seed (`world::map`).
    pub map: PathBuf,
    /// `server.seed`, only used when the map file name carries none.
    pub seed: Option<u32>,
    /// `server.tickrate`: accepted for vanilla command lines; no M1 system runs at it.
    pub tickrate: u32,
    /// `player.tickrate_sv` (16, clamped to 16..=128 as vanilla): the Network schedule's rate.
    /// Vanilla's per-player update (entity updates, EnterGame, positions) runs at
    /// `Player.serverTickInterval` (BasePlayer.cs:10937, 11070-11097; ConVar/Player.cs:14-22).
    pub player_tickrate: u32,
    pub hostname: String,
    /// `Application.loadedLevelName` for a procedural map.
    pub level: String,
    pub level_url: String,
    /// `server.leveltransfer` (vanilla true): the client asks for the map's prefabs and paths.
    pub level_transfer: bool,
    /// `nexus.endpoint`, sent in Approved and replicated.
    pub nexus_endpoint: String,
    /// `server.favoritesendpoint`, Approved's `dnsEndpoint`.
    pub favorites_endpoint: String,
    /// `server.maxplayers`, advertised to queries.
    pub max_players: u32,
    /// `server.playertimeout`: an entered player with no Tick for this long is kicked.
    pub player_timeout: Duration,
    /// `Network.Server.MaxConnectionsPerIP`; raise it for local swarms.
    pub max_connections_per_ip: usize,
    /// `rsf.spawn x,z`: `FindSpawnPoint` searches land from here instead of the SpawnHandler's
    /// `CharDistribution`.
    pub spawn_hint: Option<(f32, f32)>,
    /// `rsf.spawnpoint x,y,z[,yaw]`: every spawn lands exactly here, no land search (tools/replay
    /// aligns a recorded session's absolute tick positions with it).
    pub spawn_point: Option<([f32; 3], Option<f32>)>,
    /// `rsf.pins <file>`: ore hotspot / tree marker poses pinned from a recording (`gather::pins`).
    pub pins: Option<PathBuf>,
    /// `rsf.capture <path>`: record every packet in the tap's JSONL format (`net::capture`).
    pub capture: Option<PathBuf>,
    /// `rsf.probes <toml>`: function probes (`probe`, docs/net/PROBES.md).
    pub probes: Option<crate::probe::ProbeConfig>,
    /// `rsf.trace <toml>`: the same format armed at `#[hit]` fns too (`probe::trace`).
    pub trace: Option<crate::probe::ProbeConfig>,
    /// `rsf.watch <spec>`: per-frame entity/statics trace (`watch`, docs/net/REPLAY.md § Watch).
    pub watch: Option<String>,
    /// `rsf.query` (true): answer Steam A2S_INFO queries (`net::query`).
    pub query: bool,
    /// `rsf.physx` (cargo feature `physx`): dropped items are PhysX bodies (`item_physics::physx`).
    pub physx: bool,
    /// `server.queryport`; 0 (vanilla's default) answers on the game port.
    pub query_port: u16,
    /// `rsf.save <path>`: a vanilla `.sav` of this map whose world entities are restored.
    pub save: Option<PathBuf>,
    /// `rsf.truth <dir>` (`DEFAULT_TRUTH`): the truth dump's items.json and entities.json.
    pub truth: PathBuf,
    /// `rsf.colliders <path>` (`DEFAULT_COLLIDERS`, `task physics:bake`): prefab
    /// colliders; `none` runs on the terrain alone.
    pub colliders: Option<PathBuf>,
    /// `rsf.building <path>` (`DEFAULT_BUILDING`, `task building:bake`):
    /// construction placement data; `none`, or a missing default file, disables building.
    pub building: Option<PathBuf>,
    /// `rsf.combat <path>` (`DEFAULT_COMBAT`): skeletons, armor, damage and direction
    /// properties; `none`, or a missing default file, leaves hits without bone areas.
    pub combat: Option<PathBuf>,
    /// `server.identity` ("my_server_identity").
    pub identity: String,
    /// `ServerUsers`' cfg dir: `server/<identity>/cfg` from the command line, `rsf.cfgdir <dir>`
    /// to move it, `none` (and [`ServerConfig::new`]) for memory only.
    pub cfg_dir: Option<PathBuf>,
    /// Command-line `+<admin command> <value>` lines (`+moderatorid <id>`), run as the server
    /// console after `ServerUsers.Load`.
    pub startup: Vec<String>,
    /// `rsf.director <scenes.toml>`: the fidelity scene director (`director`).
    pub director: Option<fidelity::scenes::SceneFile>,
    pub director_path: Option<PathBuf>,
    /// `server.stability` and the `stability.*` convars.
    pub stability: crate::stability::StabilityConvars,
    /// `rsf.ai`, `rsf.navmesh`, `rsf.rustnative` (`animal::brain`).
    pub ai: crate::animal::brain::AiConvars,
    /// `decay.upgrade_*`, `decay.build_twig_cost_multiplier`, `decayentity.demolish_seconds`,
    /// `server.pve`.
    pub decay: crate::building::convars::DecayConvars,
    /// The other `decay.*` convars: upkeep and decay (`privilege`).
    pub upkeep: crate::privilege::UpkeepConvars,
    /// `craft.instant` (false): an admin's crafts finish 1 s after they start.
    pub craft_instant: bool,
    /// `rsf.persist <path>`: the world file this server owns — loaded at startup when it exists
    /// (over `rsf.save`), written on `server.saveinterval`, `server.save` and shutdown.
    pub persist: Option<PathBuf>,
    /// `server.saveinterval` (600 s).
    pub save_interval: u32,
    /// `server.savebackupcount` (2; at least 2 are kept).
    pub save_backup_count: i32,
    /// `antihack.server_occlusion_*`, `rsf.serverocclusion`, `rsf.occlusion <grid|none>`.
    pub occlusion: crate::occlusion::OcclusionConvars,
    /// `rsf.epoch <unix seconds>`: the epoch at sim second 0 instead of the wall clock (lockstep
    /// replays, so two runs are bit-identical).
    pub epoch: Option<f64>,
    /// `rsf.clock` / `rsf.realclock <seconds>`: `Time.time` / `realtimeSinceStartup` at boot (0).
    pub clock: crate::sim::BootClock,
    /// `rsf.auth steam|dev` (steam), `server.authtimeout`, `server.strictauth_steam`.
    pub auth: crate::conn::auth::AuthConvars,
    /// `rcon.*` and `+rcon.password` (`rcon`).
    pub rcon: crate::rcon::RconConvars,
    /// `clan.*`, `rsf.clans`, `rsf.clans.seed` (`clans`).
    pub clans: crate::clans::ClanConvars,
    /// `rsf.randlog`, `rsf.randstack`, `rsf.canary` (`determinism`).
    pub determ: crate::determinism::DetermConvars,
    /// `rsf.plugins`, `rsf.pluginhost` (`plugins`).
    pub plugins: crate::plugins::PluginConvars,
}

impl ServerConfig {
    pub fn new(map: impl Into<PathBuf>) -> Self {
        Self {
            bind: SocketAddr::from(([0, 0, 0, 0], 28015)),
            map: map.into(),
            seed: None,
            tickrate: 10,
            player_tickrate: 16,
            hostname: "My Untitled Rust Server".into(),
            level: "Procedural Map".into(),
            level_url: String::new(),
            level_transfer: true,
            nexus_endpoint: "https://gw.facepunch.com/nexus/".into(),
            favorites_endpoint: String::new(),
            max_players: 500,
            player_timeout: Duration::from_secs(60),
            max_connections_per_ip: 5,
            spawn_hint: None,
            spawn_point: None,
            pins: None,
            capture: None,
            probes: None,
            trace: None,
            watch: None,
            query: true,
            physx: false,
            query_port: 0,
            save: None,
            truth: PathBuf::from(DEFAULT_TRUTH),
            colliders: Some(PathBuf::from(DEFAULT_COLLIDERS)),
            building: Some(PathBuf::from(DEFAULT_BUILDING)),
            combat: Some(PathBuf::from(DEFAULT_COMBAT)),
            identity: "my_server_identity".into(),
            cfg_dir: None,
            startup: Vec::new(),
            director: None,
            director_path: None,
            stability: Default::default(),
            ai: Default::default(),
            decay: Default::default(),
            upkeep: Default::default(),
            craft_instant: false,
            persist: None,
            save_interval: 600,
            save_backup_count: 2,
            occlusion: Default::default(),
            epoch: None,
            clock: Default::default(),
            auth: Default::default(),
            rcon: Default::default(),
            clans: Default::default(),
            determ: Default::default(),
            plugins: Default::default(),
        }
    }

    /// Parses `+server.port 28015 +rsf.map out/maps/x.map …`; `rsf.map` is required.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut cfg = Self::new(PathBuf::new());
        let mut ip = cfg.bind.ip();
        let mut port = cfg.bind.port();
        let mut cfg_dir = None;
        let mut args = args.into_iter();
        while let Some(name) = args.next() {
            let key = name
                .strip_prefix('+')
                .ok_or_else(|| format!("expected +name, got {name}"))?;
            let value = args.next().ok_or_else(|| format!("{name} needs a value"))?;
            let bad = |e: &dyn std::fmt::Display| format!("{name} {value}: {e}");
            let flag = || parse_bool(&value).ok_or_else(|| bad(&"not a bool"));
            match key {
                "server.ip" => ip = value.parse().map_err(|e| bad(&e))?,
                "server.port" => port = value.parse().map_err(|e| bad(&e))?,
                "server.queryport" => cfg.query_port = value.parse().map_err(|e| bad(&e))?,
                "server.seed" => cfg.seed = Some(value.parse().map_err(|e| bad(&e))?),
                "server.tickrate" => cfg.tickrate = value.parse().map_err(|e| bad(&e))?,
                "player.tickrate_sv" => {
                    cfg.player_tickrate = value.parse::<u32>().map_err(|e| bad(&e))?.clamp(16, 128)
                }
                "server.hostname" => cfg.hostname = value,
                "server.level" => cfg.level = value,
                "server.levelurl" => cfg.level_url = value,
                "server.leveltransfer" => cfg.level_transfer = flag()?,
                "server.favoritesendpoint" => cfg.favorites_endpoint = value,
                "server.maxplayers" => cfg.max_players = value.parse().map_err(|e| bad(&e))?,
                "nexus.endpoint" => cfg.nexus_endpoint = value,
                "server.playertimeout" => cfg.player_timeout = Duration::from_secs(value.parse().map_err(|e| bad(&e))?),
                "rsf.map" => cfg.map = value.into(),
                "rsf.maxconnectionsperip" => {
                    cfg.max_connections_per_ip = value.parse().map_err(|e| bad(&e))?
                }
                "rsf.spawn" => cfg.spawn_hint = Some(parse_xz(&value).ok_or_else(|| bad(&"want x,z"))?),
                "rsf.spawnpoint" => {
                    cfg.spawn_point =
                        Some(parse_spawn_point(&value).ok_or_else(|| bad(&"want x,y,z[,yaw]"))?)
                }
                "rsf.pins" => cfg.pins = Some(value.into()),
                "rsf.capture" => cfg.capture = Some(value.into()),
                "rsf.probes" => cfg.probes = Some(crate::probe::ProbeConfig::load(Path::new(&value))?),
                "rsf.trace" => cfg.trace = Some(crate::probe::ProbeConfig::load(Path::new(&value))?),
                "rsf.watch" => cfg.watch = Some(value),
                "rsf.query" => cfg.query = flag()?,
                "rsf.physx" => cfg.physx = flag()? && (cfg!(feature = "physx") || Err(bad(&"needs the physx feature"))?),
                "rsf.save" => cfg.save = Some(value.into()),
                "rsf.truth" => cfg.truth = value.into(),
                "server.identity" => cfg.identity = value,
                "rsf.cfgdir" => cfg_dir = Some((!value.eq_ignore_ascii_case("none")).then(|| value.into())),
                "craft.instant" => cfg.craft_instant = flag()?,
                "rsf.persist" => cfg.persist = Some(value.into()),
                "rsf.epoch" => cfg.epoch = Some(value.parse().map_err(|e| bad(&e))?),
                "rsf.clock" => cfg.clock.time = value.parse().map_err(|e| bad(&e))?,
                "rsf.realclock" => cfg.clock.real = value.parse().map_err(|e| bad(&e))?,
                "server.saveinterval" => cfg.save_interval = value.parse().map_err(|e| bad(&e))?,
                "server.savebackupcount" => {
                    cfg.save_backup_count = value.parse().map_err(|e| bad(&e))?
                }
                "rsf.colliders" => cfg.colliders = (!value.eq_ignore_ascii_case("none")).then(|| value.into()),
                "rsf.director" => {
                    let f = fidelity::scenes::SceneFile::load(std::path::Path::new(&value))?;
                    cfg.director = Some(f);
                    cfg.director_path = Some(value.into());
                }
                "rsf.building" => cfg.building = (!value.eq_ignore_ascii_case("none")).then(|| value.into()),
                "rsf.combat" => {
                    cfg.combat = (!value.eq_ignore_ascii_case("none")).then(|| value.into())
                }
                k if crate::stability::StabilityConvars::owns(k) => {
                    cfg.stability.set(k, &value).map_err(|e| bad(&e))?
                }
                k if crate::building::convars::DecayConvars::owns(k) => {
                    cfg.decay.set(k, &value).map_err(|e| bad(&e))?
                }
                k if crate::privilege::UpkeepConvars::owns(k) => {
                    cfg.upkeep.set(k, &value).map_err(|e| bad(&e))?
                }
                k if crate::occlusion::OcclusionConvars::owns(k) => {
                    cfg.occlusion.set(k, &value).map_err(|e| bad(&e))?
                }
                k if crate::conn::auth::AuthConvars::owns(k) => {
                    cfg.auth.set(k, &value).map_err(|e| bad(&e))?
                }
                k if crate::rcon::RconConvars::owns(k) => cfg.rcon.set(k, &value).map_err(|e| bad(&e))?,
                k if crate::clans::ClanConvars::owns(k) => cfg.clans.set(k, &value).map_err(|e| bad(&e))?,
                k if crate::animal::brain::AiConvars::owns(k) => cfg.ai.set(k, &value).map_err(|e| bad(&e))?,
                k if crate::determinism::DetermConvars::owns(k) => cfg.determ.set(k, &value).map_err(|e| bad(&e))?,
                k if crate::plugins::PluginConvars::owns(k) => cfg.plugins.set(k, &value).map_err(|e| bad(&e))?,
                k if crate::admin::is_command(k) => cfg.startup.push(format!("{k} {value}")),
                _ => return Err(format!("unknown setting {name}")),
            }
        }
        if cfg.map.as_os_str().is_empty() {
            return Err("+rsf.map <path to .map> is required".into());
        }
        cfg.bind = SocketAddr::new(ip, port);
        cfg.cfg_dir = cfg_dir.unwrap_or_else(|| Some(PathBuf::from("server").join(&cfg.identity).join("cfg")));
        Ok(cfg)
    }

    pub fn network_period(&self) -> Duration {
        Duration::from_secs(1) / self.player_tickrate.max(1)
    }
}

/// ConsoleSystem accepts `1`/`0` as well as `true`/`false`.
pub fn parse_bool(s: &str) -> Option<bool> {
    match s.to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn parse_spawn_point(s: &str) -> Option<([f32; 3], Option<f32>)> {
    let v: Vec<f32> = s.split(',').map(|t| t.trim().parse().ok()).collect::<Option<_>>()?;
    match *v.as_slice() {
        [x, y, z] => Some(([x, y, z], None)),
        [x, y, z, yaw] => Some(([x, y, z], Some(yaw))),
        _ => None,
    }
}

fn parse_xz(s: &str) -> Option<(f32, f32)> {
    let (x, z) = s.split_once(',')?;
    Some((x.trim().parse().ok()?, z.trim().parse().ok()?))
}
