//! Botfarm orchestrator: bot scenarios on local vanillas, each replayed against ours, until the
//! stop file appears; coverage + ranked divergences in `out/botfarm/<run>/report.md`.
//! docs/net/BOTFARM-RUN.md; contracts in docs/design/BOTFARM.md.

mod archive;
mod bots;
mod capture;
mod config;
mod coverage;
mod farm;
mod findings;
mod handle;
mod install;
mod land;
mod lane;
mod probe_expand;
mod proc;
#[cfg(unix)]
mod rcon;
mod rebank;
mod replay;
mod report;
#[cfg(unix)]
mod repro;
mod scenario;
mod segments;
mod surface;
#[cfg(test)]
mod tests;
mod throughput;
mod triage;
mod triage_vs;
mod vanilla;
mod vlog;
mod world;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use config::Config;
use coverage::Coverage;
use farm::Farm;
use surface::Surface;

/// `--vanillas` lanes side by side (lane.rs), sharing the coverage and the replay slots.
fn run(cfg: &Config) -> Result<PathBuf, String> {
    let run_dir = cfg.run_dir();
    std::fs::create_dir_all(&run_dir).map_err(|e| format!("{}: {e}", run_dir.display()))?;
    if cfg.stop_file.exists() {
        eprintln!("botfarm: removing a stale {}", cfg.stop_file.display());
        _ = std::fs::remove_file(&cfg.stop_file);
    }
    match archive::record_run(cfg) {
        Ok(ri) => eprintln!("botfarm: replays with {} ({}{})", ri.exe.display(), ri.replay.commit, if ri.replay.dirty { ", dirty" } else { "" }),
        Err(e) => eprintln!("botfarm: no run.json ({e}); triage --vs against this run needs --vs-bin"),
    }
    let build = surface_build(&cfg.surface)?;
    let surface = Surface::load(&cfg.surface, surface::hierarchy(&cfg.rsre, build, &cfg.root))?;
    let coverage_path = cfg.root.join("coverage.json");
    let mut coverage = Coverage::load(&coverage_path)?;
    coverage.build = surface.build;
    coverage.save(&coverage_path)?;
    let farm = Farm::new(cfg, &surface, coverage, coverage_path);
    let errors: Vec<String> = std::thread::scope(|s| {
        let lanes: Vec<_> = (0..cfg.vanillas).map(|i| s.spawn({
            let farm = &farm;
            move || lane::run(farm, s, i).map_err(|e| format!("lane {i}: {e}"))
        })).collect();
        lanes.into_iter().filter_map(|h| h.join().unwrap_or_else(|_| Err("lane panicked".into())).err()).collect()
    });
    for e in &errors {
        eprintln!("botfarm: {e}");
    }
    _ = std::fs::remove_file(&cfg.stop_file);
    let report = report::write(&run_dir, &cfg.root, &surface)?;
    if errors.len() == cfg.vanillas as usize {
        return Err(errors.join("; "));
    }
    Ok(report)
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
            Some(run) => triage::parse_opts(args)
                .and_then(|(o, rest)| Ok((o, config::parse(rest.into_iter())?)))
                .and_then(|(o, cfg)| triage::write(&cfg, &run, &o)),
            None => Err(config::USAGE.into()),
        }
    } else if args.peek().map(String::as_str) == Some("probes-expand") {
        args.next();
        let rest: Vec<String> = args.collect();
        config::parse(std::iter::empty())
            .and_then(|cfg| probe_expand::main(&rest, &cfg.rsre, surface_build(&cfg.surface)?))
    } else if args.peek().map(String::as_str) == Some("rebank") {
        args.next();
        rebank::main(args.collect())
    } else if args.peek().map(String::as_str) == Some("archive") {
        args.next();
        let rest: Vec<String> = args.collect();
        config::parse(std::iter::empty()).and_then(|cfg| {
            cfg.stage_steam_lib()?;
            archive::main(&cfg, &rest)
        })
    } else if args.peek().map(String::as_str) == Some("report") {
        args.next();
        let cfg = config::parse(std::iter::empty()).map_err(|e| e.to_string());
        match (args.next(), cfg) {
            (Some(dir), Ok(cfg)) => {
                let dir = PathBuf::from(dir);
                segments::refresh(&dir);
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
