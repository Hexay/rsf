//! Botfarm orchestrator: bot scenarios on a local vanilla server, each replayed against ours,
//! until the stop file appears; coverage + ranked divergences in `out/botfarm/<run>/report.md`.
//! docs/net/BOTFARM-RUN.md; contracts in docs/design/BOTFARM.md.

mod bots;
mod capture;
mod config;
mod coverage;
mod findings;
mod handle;
mod proc;
#[cfg(unix)]
mod rcon;
mod replay;
mod report;
#[cfg(unix)]
mod repro;
mod scenario;
mod surface;
#[cfg(test)]
mod tests;
mod throughput;
mod triage;
mod vanilla;
mod world;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use config::Config;
use coverage::Coverage;
use surface::Surface;
use vanilla::Vanilla;

/// Boot attempts in a row before the run gives up.
const BOOT_TRIES: u32 = 3;

struct Server {
    v: Vanilla,
    k: u32,
    map: Option<PathBuf>,
    rallies: Option<PathBuf>,
    /// Wall seconds the boot took, charged to the next scenario.
    boot_s: f64,
}

/// Boots vanilla number `k` and keeps a copy of its `.map` for the replays.
fn boot(cfg: &Config, k: u32) -> Result<Server, String> {
    let started = std::time::Instant::now();
    let v = Vanilla::boot(cfg, k)?;
    let (map, rallies) = world_files(cfg, &v);
    let boot_s = started.elapsed().as_secs_f64();
    Ok(Server { v, k, map, rallies, boot_s })
}

/// The booted world's `.map`, copied beside tap-run's output, and its rally spots.
fn world_files(cfg: &Config, v: &handle::Handle) -> (Option<PathBuf>, Option<PathBuf>) {
    let map = v.map().and_then(|m| {
        // The server reads the seed and size from the file name.
        let dest = v.dir.join(m.file_name()?);
        std::fs::copy(&m, &dest).ok().map(|_| dest)
    });
    if map.is_none() {
        eprintln!("botfarm: no .map in the identity; replays use their default world");
    }
    let rallies = map.as_deref().and_then(|m| rallies(cfg, m));
    (map, rallies)
}

/// The map's rally spots (`rsf-client rallies`), computed once per map and collider bake under
/// the farm's root.
fn rallies(cfg: &Config, map: &Path) -> Option<PathBuf> {
    let out = cfg.root.join(format!("rallies-{}.json", map.file_stem()?.to_string_lossy()));
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if modified(&out).is_some_and(|o| modified(&cfg.colliders).is_none_or(|c| c <= o)) {
        return Some(out);
    }
    let mut cmd = std::process::Command::new(cfg.exe("rsf-client"));
    cmd.arg("rallies").arg("--map").arg(map).arg("--colliders").arg(&cfg.colliders).arg("--out").arg(&out);
    let log = cfg.run_dir().join("rallies.log");
    match proc::run_logged(&mut cmd, &log, std::time::Duration::from_secs(600)) {
        proc::Outcome::Exited(0) => Some(out),
        o => {
            eprintln!("botfarm: rallies {o} (see {}); bots pick spots near their spawn", log.display());
            None
        }
    }
}

fn reboot(cfg: &Config, k: u32) -> Result<Server, String> {
    let mut last = String::new();
    for i in 0..BOOT_TRIES {
        match boot(cfg, k + i) {
            Ok(s) => return Ok(s),
            Err(e) => {
                eprintln!("botfarm: boot {} failed: {e}", k + i);
                last = e;
            }
        }
    }
    Err(format!("vanilla failed to boot {BOOT_TRIES} times: {last}"))
}

fn tap_full(cfg: &Config, s: &Server) -> bool {
    capture::len(&s.v.live("tap.jsonl")) > cfg.tap_mb * 3 / 4 * (1 << 20)
}

fn run(cfg: &Config) -> Result<PathBuf, String> {
    let run_dir = cfg.run_dir();
    std::fs::create_dir_all(&run_dir).map_err(|e| format!("{}: {e}", run_dir.display()))?;
    if cfg.stop_file.exists() {
        eprintln!("botfarm: removing a stale {}", cfg.stop_file.display());
        _ = std::fs::remove_file(&cfg.stop_file);
    }
    let build = surface_build(&cfg.surface)?;
    let surface = Surface::load(
        &cfg.surface,
        surface::hierarchy(&cfg.rsre, build, &cfg.root),
    )?;
    let coverage_path = cfg.root.join("coverage.json");
    let mut coverage = Coverage::load(&coverage_path)?;
    coverage.build = surface.build;
    coverage.save(&coverage_path)?;
    let mut server = reboot(cfg, 1)?;
    let mut n = 1;
    loop {
        if cfg.stop_file.exists() || cfg.max_scenarios.is_some_and(|m| n > m) {
            break;
        }
        if !server.v.alive() || tap_full(cfg, &server) {
            eprintln!(
                "botfarm: restarting vanilla {} ({})",
                server.k,
                if server.v.alive() {
                    "capture near its cap"
                } else {
                    "died"
                }
            );
            let next = server.k + 1;
            server.v.stop();
            server = reboot(cfg, next)?;
        }
        let name = &cfg.scenarios[(n as usize - 1) % cfg.scenarios.len()];
        let mut cx = scenario::Ctx {
            cfg,
            surface: &surface,
            coverage: &mut coverage,
            coverage_path: &coverage_path,
            map: server.map.as_deref(),
            rallies: server.rallies.as_deref(),
            boot_s: std::mem::take(&mut server.boot_s),
        };
        let r = scenario::run(&mut cx, &mut server.v, server.k, n, name);
        let (acts, diff) = r.replay.as_ref().map_or((0, 0), |x| {
            (
                x.connections.iter().map(|c| c.actions).sum::<usize>(),
                x.connections.iter().map(|c| c.differ).sum::<usize>(),
            )
        });
        println!(
            "s{n} {name}: {} — {} coverage lines, {} new entries, {diff}/{acts} actions differ{}",
            r.status,
            r.coverage_lines,
            r.new_keys.len(),
            r.error
                .as_deref()
                .map(|e| format!(" ({e})"))
                .unwrap_or_default()
        );
        if let Err(e) = report::write(&run_dir, &cfg.root, &surface) {
            eprintln!("botfarm: report: {e}");
        }
        n += 1;
    }
    server.v.stop();
    _ = std::fs::remove_file(&cfg.stop_file);
    report::write(&run_dir, &cfg.root, &surface)
}

fn surface_build(p: &Path) -> Result<u32, String> {
    let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let v: serde_json::Value =
        serde_json::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))?;
    v["build"]
        .as_u64()
        .map(|b| b as u32)
        .ok_or_else(|| format!("{}: no build", p.display()))
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    #[cfg(unix)]
    if args.peek().map(String::as_str) == Some("repro") {
        args.next();
        return repro::main(args.collect()).map_or_else(
            |e| {
                eprintln!("botfarm repro: {e}");
                ExitCode::from(2)
            },
            |()| ExitCode::SUCCESS,
        );
    }
    let result = if args.peek().map(String::as_str) == Some("triage") {
        args.next();
        match args.next() {
            Some(run) => config::parse(args).and_then(|cfg| triage::write(&cfg, &run)),
            None => Err(config::USAGE.into()),
        }
    } else if args.peek().map(String::as_str) == Some("report") {
        args.next();
        let cfg = config::parse(std::iter::empty()).map_err(|e| e.to_string());
        match (args.next(), cfg) {
            (Some(dir), Ok(cfg)) => {
                let dir = PathBuf::from(dir);
                let root = dir.parent().map_or(cfg.root.clone(), Path::to_path_buf);
                Surface::load(&cfg.surface, std::collections::HashMap::new())
                    .and_then(|s| report::write(&dir, &root, &s))
            }
            (None, _) => Err(config::USAGE.into()),
            (_, Err(e)) => Err(e),
        }
    } else {
        config::parse(args).and_then(|cfg| {
            cfg.stage_steam_lib()?;
            run(&cfg)
        })
    };
    match result {
        Ok(path) => {
            println!("report: {}", path.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("botfarm: {e}");
            ExitCode::from(2)
        }
    }
}
