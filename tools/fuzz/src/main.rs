//! fuzz: robustness fuzzer for rsf-server (in-process lockstep Sim, no RakNet) and rsf-raknet
//! (its sans-IO state machine). Our server only: no vanilla oracle. See docs/server/FUZZ.md.
//!
//! ```text
//! fuzz run [--seconds 60] [--jobs 2] [--seed 1] [--world real|synthetic] [--slow-ms 100]
//!          (--world defaults to real when its out/ files exist, else synthetic)
//!          [--mode sim|raknet|all] [--out out/fuzz]
//! fuzz repro <case.json> [--slow-ms 100]      replays one case; exit 1 if it still fails
//! fuzz seeds [--corpus out/corpus]            rebuilds out/fuzz/seeds.jsonl from the corpus taps
//!                                             (optional: synthesized seeds are always added)
//! fuzz raknet [--seconds 30] [--seed 1]
//! ```
//! Exit 0: no failures; 1: failures (report in `<out>/report.md`); 2: bad input.

mod allow;
mod campaign;
mod case;
mod cputime;
mod failure;
mod generate;
mod handled;
mod minimize;
mod oracle;
mod orchestrate;
mod probe;
mod raknet;
mod report;
mod rng;
mod runner;
mod seeds;
mod synth;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
mod view;
mod worker;
mod world;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::generate::{ADMINS, Gen};
use crate::world::World0;

const SEEDS: &str = "out/fuzz/seeds.jsonl";
const CORPUS: &str = "out/corpus";
const SURFACE: &str = "data/surface/26139947/surface.json";

struct Args {
    cmd: String,
    pos: Vec<String>,
    flags: Vec<(String, String)>,
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut it = std::env::args().skip(1);
        let cmd = it.next().ok_or("usage: see tools/fuzz/src/main.rs")?;
        let (mut pos, mut flags) = (Vec::new(), Vec::new());
        while let Some(a) = it.next() {
            match a.strip_prefix("--") {
                Some(k) => flags.push((k.to_owned(), it.next().ok_or(format!("--{k} needs a value"))?)),
                None => pos.push(a),
            }
        }
        Ok(Self { cmd, pos, flags })
    }

    fn get(&self, k: &str) -> Option<&str> {
        self.flags.iter().rev().find(|f| f.0 == k).map(|f| f.1.as_str())
    }

    fn num<T: std::str::FromStr>(&self, k: &str, default: T) -> Result<T, String> {
        self.get(k).map_or(Ok(default), |v| v.parse().map_err(|_| format!("--{k}: bad value {v:?}")))
    }

    fn path(&self, k: &str, default: &str) -> PathBuf {
        PathBuf::from(self.get(k).unwrap_or(default))
    }
}

fn main() -> ExitCode {
    if let Ok(f) = tracing_subscriber::EnvFilter::try_from_env("RUST_LOG") {
        tracing_subscriber::fmt().with_env_filter(f).with_writer(std::io::stderr).init();
    }
    failure::install_panic_hook();
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("fuzz: {e}");
            ExitCode::from(2)
        }
    }
}

/// Corpus seeds when there is a corpus (or an extracted pool), plus the synthesized ones always.
fn load(a: &Args) -> Result<(World0, Gen), String> {
    let seeds_path = a.path("seeds", SEEDS);
    let corpus = Path::new(CORPUS);
    if !seeds_path.exists() && corpus.exists() {
        let n = seeds::extract(corpus, &seeds_path)?;
        eprintln!("fuzz: {n} seeds → {}", seeds_path.display());
    }
    let mut pool = if seeds_path.exists() { seeds::load(&seeds_path)? } else { Vec::new() };
    let recorded = pool.len();
    let surface = generate::surface::Surface::load(&a.path("surface", SURFACE))?;
    pool.extend(synth::seeds(&surface));
    let handled = handled::scan(&a.path("server-src", handled::SERVER_SRC), &surface);
    if a.cmd == "batch" {
        eprintln!(
            "fuzz: {recorded} corpus + {} synthesized seeds; {} of {} surface RPCs handled",
            pool.len() - recorded,
            handled.len(),
            surface.rpcs.len()
        );
    }
    let w = World0::load(a.get("world").unwrap_or(world::default_name()), &ADMINS)?;
    let g = Gen::new(pool, surface, &handled, w.item_ids(), w.shortnames());
    Ok((w, g))
}

/// `Ok(false)`: the fuzzer found failures.
fn run() -> Result<bool, String> {
    let a = Args::parse()?;
    allow::load(&a.path("allow", "data/fuzz-allow.toml"))?;
    let slow_ms: u128 = a.num("slow-ms", 100)?;
    let out = a.path("out", "out/fuzz");
    match a.cmd.as_str() {
        "seeds" => {
            let n = seeds::extract(&a.path("corpus", "out/corpus"), &a.path("out", SEEDS))?;
            println!("{n} seeds");
            Ok(true)
        }
        "run" => {
            let seconds: f64 = a.num("seconds", 60.0)?;
            let seed: u64 = a.num("seed", 1)?;
            let mode = a.get("mode").unwrap_or("all");
            let mut clean = true;
            if mode == "sim" || mode == "all" {
                let o = orchestrate::RunOpts {
                    seconds,
                    jobs: a.num("jobs", 2)?,
                    seed,
                    world: a.get("world").unwrap_or(world::default_name()).to_owned(),
                    slow_ms,
                    out: out.clone(),
                };
                clean &= orchestrate::run(&o)?.is_empty();
            }
            if mode == "raknet" || mode == "all" {
                let secs = if mode == "all" { (seconds / 4.0).max(5.0) } else { seconds };
                clean &= raknet::run(secs, seed, &out)?;
            }
            Ok(clean)
        }
        "worker" => {
            let (w, g) = load(&a)?;
            let o = worker::Opts {
                seconds: a.num("seconds", 60.0)?,
                start: a.num("seed", 1)?,
                stride: a.num("stride", 1)?,
                slow_ms,
                out,
                result: a.path("result", "out/fuzz/run/worker.json"),
                progress: a.path("progress", "out/fuzz/run/worker.seed"),
            };
            worker::run(&w, &g, &o).map(|()| true)
        }
        "batch" => {
            let (w, g) = load(&a)?;
            let log = a.get("log").map(PathBuf::from);
            let mut stats = campaign::Stats::default();
            let found = campaign::batch(&w, &g, a.num("seed", 1)?, slow_ms, &mut stats, log.as_deref());
            if let Some(f) = &found {
                println!("{}: {}", f.failure.signature(), f.failure.detail());
            }
            println!("{}", serde_json::to_string(&stats).unwrap_or_default());
            Ok(found.is_none())
        }
        "repro" => {
            let p = a.pos.first().ok_or("repro needs a case.json")?;
            let case = case::Case::load(Path::new(p))?;
            let w = World0::load(&case.world, &case.moderators)?;
            match campaign::replay(&w, &case, slow_ms) {
                Some(f) => {
                    println!("{}: {}", f.signature(), f.detail());
                    Ok(false)
                }
                None => {
                    println!("no failure ({} ops)", case.ops.len());
                    Ok(true)
                }
            }
        }
        "raknet" => raknet::run(a.num("seconds", 30.0)?, a.num("seed", 1)?, &out),
        "raknet-repro" => raknet::repro(Path::new(a.pos.first().ok_or("raknet-repro needs a case.json")?)),
        c => Err(format!("unknown command {c:?}")),
    }
}
