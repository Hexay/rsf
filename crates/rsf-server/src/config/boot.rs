//! The server binary's boot settings: the command line and the cfg folder's `serverauto.cfg` and
//! `server.cfg`, in vanilla's order (docs/server/ADMIN.md § Cfg files). Only `main` reads them:
//! `ServerConfig::from_args` alone (replays, det runs, bots) opens no file.

use std::collections::HashSet;
use std::io::Read;
use std::path::Path;

use super::ServerConfig;
use crate::conn::convar_index::needs_scene;
use crate::conn::convars::ConsoleVars;
use crate::console::{Arg, Source, cfg_files, file_lines};

/// port: Bootstrap.Init_Config — the variables' part, before anything of the world loads: the command
/// line, `server.readcfg`, a `server_id` (and with it `serverauto.cfg`) when there is none, and
/// `Bootstrap.Start`'s command line again. An unreadable cfg file is logged, the boot goes on.
#[crate::probe::hit]
pub fn init_config(args: Vec<String>) -> Result<ServerConfig, String> {
    let first = ServerConfig::from_args(live_defaults().chain(args.iter().cloned()))?;
    let Some(dir) = first.cfg_dir else { return Ok(first) };
    let path = first.truth.join("convars.json");
    let json = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut boot = Boot {
        cfg: ServerConfig::new(""),
        vars: ConsoleVars::from_json(&json).map_err(|e| e.to_string())?.at_boot(),
        in_files: HashSet::new(),
    };
    boot.cfg.apply_args(live_defaults())?;
    let startup: Vec<(String, String)> = args
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[k, v]| (k.trim_start_matches('+').to_lowercase(), v.clone()))
        .filter(|(k, _)| boot.vars.get(k).is_some())
        .collect();
    // TODO(exact): vanilla ignores a replicated variable on the command line altogether (it runs as the
    // absent client's); ours does so only when a cfg file sets it.
    for (k, v) in &startup {
        if !boot.vars.is_replicated(k) {
            boot.vars.set(k, v);
        }
    }
    match cfg_files::read_cfg(&dir, |path, text| boot.run_file(path, text)) {
        Ok(done) => tracing::info!("{done} ({})", dir.display()),
        Err(e) => tracing::error!("server.readcfg {}: {e}", dir.display()),
    }
    boot.server_id(&dir);
    boot.command_line(args, startup)
}

/// The PhysX switches: on for a live server alone, under its cfg files and its command line.
const PHYSX: [&str; 3] = ["rsf.physx", "rsf.physx.rides", "rsf.physx.thrown"];

fn live_defaults() -> impl Iterator<Item = String> {
    let on: &[&str] = if cfg!(feature = "physx") { &PHYSX } else { &[] };
    on.iter().flat_map(|k| [format!("+{k}"), "1".to_owned()])
}

struct Boot {
    cfg: ServerConfig,
    vars: ConsoleVars,
    /// The variables a cfg file set.
    in_files: HashSet<String>,
}

impl Boot {
    /// `ConsoleSystem.RunFile` before the world exists: a variable is set, a command waits for the world.
    fn run_file(&mut self, path: &Path, text: &str) {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        tracing::info!("Running {}", path.display());
        for line in file_lines(text) {
            let Some(mut arg) = Arg::parse(Source::Server, line) else { continue };
            let known = arg.resolve(&self.vars);
            let name = arg.name.as_str();
            if self.vars.get(name).is_some() && known {
                match arg.args.0.first() {
                    Some(value) => self.set(&file, name, value),
                    None => tracing::info!("{file}: {name} has no value, not set"),
                }
            } else if PHYSX.contains(&name) {
                let value = arg.args.0.first().cloned().unwrap_or_default();
                match self.cfg.apply_args([format!("+{name}"), value.clone()]) {
                    Ok(_) => tracing::info!("{file}: {name} = {value}"),
                    Err(e) => tracing::warn!("{file}: {e}: not used"),
                }
            } else if name == "server.readcfg" {
                tracing::warn!("{file}: {name} inside a cfg file is skipped");
            } else if crate::admin::is_command(name) {
                // Gotcha: vanilla runs it here, so an `ownerid` line empties users.cfg and bans.cfg (its save precedes their load)
                tracing::info!("{file}: {name} runs when the world is loaded");
                self.cfg.startup.push(format!("{name} {}", arg.full));
            } else if known {
                tracing::warn!("{file}: {name} is a vanilla command this server does not have yet, skipped");
            } else {
                let typed = name.strip_prefix("global.").filter(|_| arg.bare).unwrap_or(name);
                tracing::warn!("{file}: no setting or command '{typed}', skipped");
            }
        }
    }

    fn set(&mut self, file: &str, name: &str, value: &str) {
        if needs_scene(name) {
            tracing::warn!("{file}: {name} cannot be set before the world is loaded, skipped (as vanilla does)");
            return;
        }
        self.vars.set(name, value);
        let value = self.vars.get(name).unwrap_or_default().to_owned();
        tracing::info!("{file}: {name} = {}", if secret(name) { "(hidden)" } else { &value });
        if let Err(e) = self.cfg.apply_args([format!("+{name}"), value.clone()]) {
            tracing::warn!("{file}: {e}: not used");
            return;
        }
        self.cfg.convars.push((name.to_owned(), value));
        self.in_files.insert(name.to_owned());
    }

    /// `server_id`: a new one, and `serverauto.cfg` written with it, when no file and no argument has one.
    fn server_id(&mut self, dir: &Path) {
        const NAME: &str = "server.server_id";
        if self.vars.get(NAME).is_none_or(str::is_empty) {
            match new_guid() {
                Ok(id) => self.vars.set(NAME, &id),
                Err(e) => return tracing::error!("{NAME}: {e}"),
            }
            if let Err(e) = cfg_files::write_auto(dir, &self.vars) {
                tracing::error!("server.writecfg {}: {e}", dir.display());
            }
        }
        let id = self.vars.get(NAME).unwrap_or_default().to_owned();
        self.cfg.convars.push((NAME.to_owned(), id));
    }

    /// The command line over the files, but for a replicated variable a file set.
    fn command_line(self, args: Vec<String>, startup: Vec<(String, String)>) -> Result<ServerConfig, String> {
        let Self { cfg, vars, in_files } = self;
        let file_wins = |k: &str| in_files.contains(k) && vars.is_replicated(k);
        for (k, _) in startup.iter().filter(|(k, _)| in_files.contains(k)) {
            let winner = if file_wins(k) { "the cfg file (vanilla ignores this one on the command line)" } else { "the command line" };
            tracing::info!("{k} is in a cfg file and on the command line: {winner} wins");
        }
        let kept = args.chunks(2).filter(|c| !file_wins(&c[0].trim_start_matches('+').to_lowercase())).flatten().cloned();
        let mut cfg = cfg.with_args(kept)?;
        cfg.convars.extend(startup.into_iter().filter(|(k, _)| !file_wins(k)));
        Ok(cfg)
    }
}

fn secret(name: &str) -> bool {
    ["password", "secret", "token", "key", "azure"].iter().any(|s| name.contains(s))
}

/// `Guid.NewGuid().ToString("N")`: 16 random bytes with the version 4 and variant bits.
fn new_guid() -> std::io::Result<String> {
    let mut b = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}
