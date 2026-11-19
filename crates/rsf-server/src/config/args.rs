//! `+name value` command-line parsing into [`ServerConfig`].

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{ServerConfig, parse_bool};

/// `none` (any case) = off.
fn path_or_none(value: String) -> Option<PathBuf> {
    (!value.eq_ignore_ascii_case("none")).then(|| value.into())
}

impl ServerConfig {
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
                "rsf.climate" => cfg.climate = value.into(),
                "server.identity" => cfg.identity = value,
                "rsf.cfgdir" => cfg_dir = Some(path_or_none(value)),
                "craft.instant" => cfg.craft_instant = flag()?,
                "rsf.persist" => cfg.persist = Some(value.into()),
                "rsf.epoch" => cfg.epoch = Some(value.parse().map_err(|e| bad(&e))?),
                "rsf.clock" => cfg.clock.time = value.parse().map_err(|e| bad(&e))?,
                "rsf.realclock" => cfg.clock.real = value.parse().map_err(|e| bad(&e))?,
                "server.saveinterval" => cfg.save_interval = value.parse().map_err(|e| bad(&e))?,
                "server.savebackupcount" => {
                    cfg.save_backup_count = value.parse().map_err(|e| bad(&e))?
                }
                "rsf.colliders" => cfg.colliders = path_or_none(value),
                "rsf.director" => {
                    let f = fidelity::scenes::SceneFile::load(std::path::Path::new(&value))?;
                    cfg.director = Some(f);
                    cfg.director_path = Some(value.into());
                }
                "rsf.building" => cfg.building = path_or_none(value),
                "rsf.combat" => cfg.combat = path_or_none(value),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_flags_override_their_defaults() {
        let args = |v: &[&str]| ServerConfig::from_args(v.iter().map(|s| s.to_string()));
        let d = args(&["+rsf.map", "m.map"]).unwrap();
        assert_eq!((d.climate.to_str(), d.combat.as_deref()), (Some(super::super::DEFAULT_CLIMATE), Some(Path::new(super::super::DEFAULT_COMBAT))));
        let c = args(&["+rsf.map", "m.map", "+rsf.climate", "out/s/climate.json", "+rsf.combat", "none"]).unwrap();
        assert_eq!((c.climate, c.combat), (PathBuf::from("out/s/climate.json"), None));
    }
}
