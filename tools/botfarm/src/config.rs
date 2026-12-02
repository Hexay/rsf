//! `botfarm` flags (docs/net/BOTFARM-RUN.md).

use std::path::PathBuf;

use crate::world::{self, World};

pub const USAGE: &str = "usage: botfarm [--run NAME] [--bots N] [--groups G] [--vanillas V] [--scenarios reach,auto,<template>,…] [--duration SECS]
    [--world bigmap|default] [--colliders out/physics/<build>/colliders5.bin]
    [--max-scenarios N] [--stub] [--seed S] [--server-dir DIR] [--port P] [--world-seed S]
    [--stop-file F] [--surface F] [--rsre EXE] [--bin-dir DIR] [--replay-timeout SECS] [--tap-mb MB] [--console] [--probes data/probes.toml] [--segment SECS] [--vs-bin COMMIT|PATH] [--save F.sav]
botfarm report <out/botfarm/RUN>      rebuild report.md + summary.json from a run's scenario.json files
botfarm triage <RUN|out/botfarm/RUN> [--colliders F] [--bin-dir DIR] [--replay-dir NAME] [--only 3,25] [--segments]
    [--vs PREV-RUN [--vs-bin COMMIT|PATH] [--jobs N] [--probes F]]   divergences by cause → <run>/triage.md (--vs: triage-vs-<prev>.md)
botfarm rebank [RUN…] [--last K] [--jobs N] [--probes F]   the last K hunts' windows on this build → out/botfarm/rebank-<commit>.md
botfarm archive [--exe PATH] [--commit SHA [--profile P]]   keep the replay binary in out/bin/<commit>/
botfarm probes-expand IN.toml [--out F] [--rsre EXE]   callees/callers = N → one probe per fn (rsre xref; --probes does it itself)";

/// First fake SteamID; bot i is `BOT_BASE + i` (BOTFARM.md "Bot CLI").
pub const BOT_BASE: u64 = 76_561_190_000_000_000;
/// Port slot `s` (install.rs) is `--port + LANE_PORTS * s` (+1 rcon, +2 query); 28965 is map-sav's.
const LANE_PORTS: u16 = 20;

#[derive(Debug, Clone)]
pub struct Config {
    pub run: String,
    pub root: PathBuf,
    /// Bots per group.
    pub bots: u32,
    /// Isolated bot groups per scenario, each at its own rally spot (docs/net/BOTFARM-RUN.md).
    pub groups: u32,
    /// Vanillas run side by side, one per install (`install.rs`), each playing its own scenarios.
    pub vanillas: u32,
    /// The build's collider bake: `rsf-client rallies` reads monument no-build volumes and rocks
    /// from it, the replays collide against it.
    pub colliders: PathBuf,
    pub scenarios: Vec<String>,
    pub duration: u32,
    pub max_scenarios: Option<u32>,
    /// Plain `rsf-client join … --cmd` clients instead of `rsf-client bot`.
    pub stub: bool,
    pub seed: u64,
    pub server_dir: PathBuf,
    pub port: u16,
    pub world: &'static World,
    /// `world.seed` unless `--world-seed` overrides it.
    pub world_seed: u32,
    pub stop_file: PathBuf,
    pub surface: PathBuf,
    pub rsre: PathBuf,
    /// Where `rsf-client.exe` and `replay.exe` are (default: beside this exe, i.e. `<target>/sim`).
    pub bin_dir: PathBuf,
    pub replay_timeout: u32,
    /// The mod stops writing at `RSF_TAP_MAX_MB`; vanilla is restarted at 3/4 of it.
    pub tap_mb: u64,
    /// Replays compare ConsoleMessage replies too (`replay --console`); their causes rank apart.
    pub console: bool,
    /// The tap mod's function probes (docs/net/PROBES.md); each scenario keeps its probe.jsonl slice.
    pub probes: Option<PathBuf>,
    /// `--segment K`: vanilla saves every K s inside a window; each segment replays from its own
    /// save (`segments.rs`).
    pub segment: Option<u32>,
    /// `--vs-bin <commit|path>`: each kept scenario is also replayed with this (the previous
    /// hunt's) binary while the lane plays on, so a later `triage --vs` finds it done.
    pub vs_bin: Option<String>,
    /// `--save F`: boot vanilla from this `.sav` (its `.map` beside it, same base name) instead
    /// of the world's, e.g. a hunt window's `window.sav` to probe vanilla on that world state.
    pub save: Option<PathBuf>,
}

impl Config {
    /// The `.sav` vanilla boots from: `--save`, else the world's.
    pub fn boot_save(&self) -> Option<PathBuf> {
        self.save.clone().or_else(|| self.world.save.map(PathBuf::from))
    }

    /// Every bot of every group.
    pub fn ids(&self) -> Vec<u64> {
        (0..u64::from(self.bots * self.groups)).map(|i| BOT_BASE + i).collect()
    }

    /// A lane's copy: its install and port slot's range.
    pub fn lane(&self, slot: u32, server_dir: PathBuf) -> Self {
        Self { server_dir, port: self.port + LANE_PORTS * slot as u16, ..self.clone() }
    }

    pub fn run_dir(&self) -> PathBuf {
        self.root.join(&self.run)
    }

    pub fn exe(&self, name: &str) -> PathBuf {
        self.bin_dir
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    }

    /// Copies libsteam_api.so beside rsf-client/replay when missing: ELF has no delay-load and
    /// steamworks-sys leaves it in its build dir (docs/client/HEADLESS-CLIENT.md). No-op elsewhere.
    pub fn stage_steam_lib(&self) -> Result<(), String> {
        const LIB: &str = "libsteam_api.so";
        if !cfg!(target_os = "linux") || self.bin_dir.join(LIB).exists() {
            return Ok(());
        }
        let roots: Vec<PathBuf> = std::iter::once(self.bin_dir.join("build")).chain(cargo_build_dir(&self.bin_dir)).collect();
        let found = roots
            .iter()
            .filter_map(|r| std::fs::read_dir(r).ok())
            .flatten()
            .filter_map(Result::ok)
            .filter(|d| d.file_name().to_string_lossy().starts_with("steamworks-sys-"))
            .map(|d| d.path().join("out").join(LIB))
            .find(|p| p.exists())
            .ok_or_else(|| {
                let roots: Vec<String> = roots.iter().map(|r| r.display().to_string()).collect();
                format!("no {LIB} under {{{}}}/steamworks-sys-*/out", roots.join(","))
            })?;
        std::fs::copy(&found, self.bin_dir.join(LIB)).map(drop).map_err(|e| format!("{}: {e}", found.display()))
    }
}

/// `<build-dir>/<profile>/build` when cargo's build dir is split from the target dir
/// (`CARGO_BUILD_BUILD_DIR`, devbox2): build-script outputs live there, not under `bin_dir`.
fn cargo_build_dir(bin_dir: &std::path::Path) -> Option<PathBuf> {
    let out = std::process::Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    Some(PathBuf::from(meta.get("build_directory")?.as_str()?).join(bin_dir.file_name()?).join("build"))
}

fn num<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("not a number: {s}"))
}

fn default_run() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("run-{secs}")
}

pub fn parse(args: impl Iterator<Item = String>) -> Result<Config, String> {
    let bin_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_default();
    let w = world::find(world::BUILD)?;
    let mut world_seed = None;
    let mut c = Config {
        run: default_run(),
        root: PathBuf::from("out/botfarm"),
        bots: 3,
        groups: 1,
        vanillas: 1,
        colliders: PathBuf::from("out/physics/26139947/colliders5.bin"),
        scenarios: vec!["reach".into(), "auto".into()],
        duration: 90,
        max_scenarios: None,
        stub: false,
        seed: 1,
        server_dir: PathBuf::from(if cfg!(windows) {
            r"C:\rust-builds\staging-26139947"
        } else {
            "/srv/agents/work/rust-builds/26139947"
        }),
        port: 28955,
        world: w,
        world_seed: 0,
        stop_file: PathBuf::from("out/botfarm/STOP"),
        surface: PathBuf::from("data/surface/26139947/surface.json"),
        rsre: PathBuf::from(format!("tools/rsre/bin/Release/net9.0/rsre{}", std::env::consts::EXE_SUFFIX)),
        bin_dir,
        replay_timeout: 900,
        tap_mb: 2048,
        console: false,
        probes: None,
        segment: None,
        vs_bin: None,
        save: None,
    };
    let mut it = args;
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--run" => c.run = val()?,
            "--bots" => c.bots = num(&val()?)?,
            "--groups" => c.groups = num(&val()?)?,
            "--vanillas" => c.vanillas = num(&val()?)?,
            "--world" => c.world = world::find(&val()?)?,
            "--colliders" => c.colliders = val()?.into(),
            "--scenarios" => c.scenarios = val()?.split(',').map(str::to_owned).collect(),
            "--duration" => c.duration = num(&val()?)?,
            "--max-scenarios" => c.max_scenarios = Some(num(&val()?)?),
            "--stub" => c.stub = true,
            "--seed" => c.seed = num(&val()?)?,
            "--server-dir" => c.server_dir = val()?.into(),
            "--port" => c.port = num(&val()?)?,
            "--world-seed" => world_seed = Some(num(&val()?)?),
            "--stop-file" => c.stop_file = val()?.into(),
            "--surface" => c.surface = val()?.into(),
            "--rsre" => c.rsre = val()?.into(),
            "--bin-dir" => c.bin_dir = val()?.into(),
            "--replay-timeout" => c.replay_timeout = num(&val()?)?,
            "--tap-mb" => c.tap_mb = num(&val()?)?,
            "--console" => c.console = true,
            "--probes" => c.probes = Some(val()?.into()),
            "--segment" => c.segment = Some(num(&val()?)?).filter(|k| *k > 0),
            "--vs-bin" => c.vs_bin = Some(val()?),
            "--save" => c.save = Some(val()?.into()),
            other => return Err(format!("unknown flag {other}\n{USAGE}")),
        }
    }
    c.world_seed = world_seed.unwrap_or(c.world.seed);
    if let Some(p) = &c.probes {
        c.probes = Some(crate::probe_expand::auto(p, &c.rsre, crate::surface_build(&c.surface)?, &c.root)?);
    }
    if c.bots == 0 || c.groups == 0 || c.vanillas == 0 || c.scenarios.is_empty() {
        return Err(format!("need at least one bot, group, vanilla and scenario\n{USAGE}"));
    }
    Ok(c)
}
