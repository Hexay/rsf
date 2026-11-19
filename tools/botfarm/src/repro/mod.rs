//! `botfarm repro`: one vanilla kept warm across calls, a scripted bot window on it replayed
//! against ours per `run` (docs/net/REPRO.md). State in `out/botfarm/repro/state.json`.

mod run;

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::config::{self, Config};
use crate::handle::Handle;
use crate::{capture, proc, vanilla};

const USAGE: &str = "usage: botfarm repro up [--probes data/probes.toml] [botfarm flags: --world --port --colliders …]
       botfarm repro run <script> [--reset] [--duration SECS] [--rally x,z] [--seed S] [--probes F]
       botfarm repro status | down";

#[derive(Debug, Serialize, Deserialize)]
struct State {
    /// tap-run.sh's pid (it stops the server and undeploys the mod on exit).
    pid: u32,
    handle: Handle,
    /// The `up` flags, re-parsed by every `run`.
    args: Vec<String>,
    map: Option<PathBuf>,
    rallies: Option<PathBuf>,
    /// Windows recorded so far (the next one's markers are `start-<runs+1>`).
    runs: u32,
    /// Entities the scripts placed since the last `--reset`.
    placed: Vec<u64>,
}

fn config(args: &[String]) -> Result<Config, String> {
    let mut c = config::parse(args.iter().cloned())?;
    // Agents sharing out/ each keep their own warm vanilla's state (REPRO.md § Sharing).
    c.run = std::env::var("BOTFARM_REPRO_RUN").unwrap_or_else(|_| "repro".into());
    if !args.iter().any(|a| a == "--bots") {
        c.bots = 1;
    }
    c.groups = 1;
    Ok(c)
}

fn state_path() -> Result<PathBuf, String> {
    Ok(config(&[])?.run_dir().join("state.json"))
}

impl State {
    fn load() -> Result<Self, String> {
        let p = state_path()?;
        let s = std::fs::read_to_string(&p).map_err(|_| format!("no {}: run `botfarm repro up` first", p.display()))?;
        serde_json::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))
    }

    fn save(&self) -> Result<(), String> {
        let p = state_path()?;
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&p, s).map_err(|e| format!("{}: {e}", p.display()))
    }

    fn alive(&self) -> bool {
        std::path::Path::new(&format!("/proc/{}", self.pid)).exists()
    }
}

fn up(args: Vec<String>) -> Result<(), String> {
    if let Ok(s) = State::load()
        && s.alive()
    {
        return Err(format!("already up (tap-run pid {}); `botfarm repro down` first", s.pid));
    }
    let cfg = config(&args)?;
    cfg.stage_steam_lib()?;
    vanilla::wait_idle(&cfg)?;
    let t = Instant::now();
    let dir = cfg.run_dir().join("vanilla");
    // Its own process group: the server outlives this call and its caller's Ctrl-C.
    let v = vanilla::Vanilla::start(&cfg, &dir, |c| {
        c.process_group(0);
    })?;
    let (map, rallies) = crate::lane::world_files(&cfg, &v);
    let (pid, handle) = v.detach();
    State { pid, handle, args, map, rallies, runs: 0, placed: Vec::new() }.save()?;
    println!("repro: vanilla up in {:.0} s (tap-run pid {pid}, port {}); log {}", t.elapsed().as_secs_f64(), cfg.port, dir.display());
    Ok(())
}

fn down() -> Result<(), String> {
    let s = State::load()?;
    _ = std::fs::write(&s.handle.stop, b"stop");
    if proc::poll(Duration::from_secs(180), || (!s.alive()).then_some(())).is_none() {
        _ = std::process::Command::new("kill").arg(s.pid.to_string()).status();
        eprintln!("repro: tap-run {} ignored its stop file for 180 s; sent SIGTERM", s.pid);
    }
    for f in ["tap.jsonl", "rand.jsonl", "probe.jsonl", "watch.jsonl"] {
        _ = std::fs::remove_file(s.handle.dir.join(f));
    }
    _ = std::fs::remove_file(state_path()?);
    println!("repro: down");
    Ok(())
}

fn status() -> Result<(), String> {
    let s = State::load()?;
    let servers = vanilla::running(&s.handle.server_dir)?;
    let tap_mb = capture::len(&s.handle.live("tap.jsonl")) >> 20;
    println!(
        "repro: tap-run pid {} {}, RustDedicated {servers:?}, runs {}, placed {}, live tap {tap_mb} MB, map {:?}",
        s.pid,
        if s.alive() { "alive" } else { "GONE" },
        s.runs,
        s.placed.len(),
        s.map,
    );
    Ok(())
}

pub fn main(args: Vec<String>) -> Result<(), String> {
    let mut it = args.into_iter();
    match it.next().as_deref() {
        Some("up") => up(it.collect()),
        Some("down") => down(),
        Some("status") => status(),
        Some("run") => run::run(it.collect()),
        _ => Err(USAGE.into()),
    }
}
