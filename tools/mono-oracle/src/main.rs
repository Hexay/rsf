//! Differential oracle: vanilla's own managed methods, run by Unity's Mono embedded in-process,
//! against our ports. See research/mono-oracle.md.
//!
//! usage: mono-oracle check|fuzz [N]|bench|floatcheck [case…]; `synth` is the oracle batch's vanilla side
//! (docs/oracle/BATCH.md).
//!   RSF_MONO_INSTALL = the Rust install to read Mono + Managed from (default build 26139947's).

mod absent;
mod api;
mod cases;
mod codec;
mod collections;
mod convs;
mod dict;
mod statics;
mod sysrandom;
mod engine;
mod faithful;
mod keep;
mod singles;
mod icalls;
mod inputs;
mod mono;
mod objects;
mod oracle;
mod pose;
mod reflect;
mod report;
mod recheck;
mod standins;
mod randcheck;
mod ranges;
mod rows;
mod stepdiff;
mod synth;
mod steplog;
mod steppick;
mod stepvanilla;
mod transform;
mod itemdefs;
mod itemgen;
mod typenames;
mod widen;
mod unity_cases;
mod value;
mod vcmd;
mod vfuzz;
mod vport;
mod vport_spawn;
mod graph;

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use cases::Case;
use mono::Mono;
use oracle::Bound;

const DEFAULT_INSTALL: &str = "/srv/agents/work/rust-builds/26139947";

/// `synth` started outside the box's one synth slot runs again inside it (docs/net/LOCKS.md § Memory admission).
fn enter_synth_slot() -> Result<(), String> {
    const ENTERED: &str = "RSF_SYNTH_SLOT";
    let held = std::env::var("RSF_HELD_LOCKS").is_ok_and(|l| l.split_whitespace().any(|l| l == "synth"));
    if held || std::env::var_os(ENTERED).is_some() {
        return Ok(());
    }
    let locked = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../locked.sh");
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let err = Command::new(&locked).arg("synth").arg(exe).args(std::env::args_os().skip(1)).env(ENTERED, "1").exec();
    Err(format!("{}: {err}", locked.display()))
}

fn run() -> Result<bool, String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return Err("usage: mono-oracle check|fuzz [N]|bench|floatcheck [case…]".into());
    }
    let cmd = args.remove(0);
    if cmd == "synth" || cmd == "recheck" {
        enter_synth_slot()?;
    }
    let n = match args.first().and_then(|a| a.parse::<u64>().ok()) {
        Some(n) => {
            args.remove(0);
            n
        }
        None => 200_000,
    };
    if cmd == "steppick" {
        let [f, spec, dir] = args.as_slice() else { return Err("steppick FN INPUT DIR".into()) };
        let dir = PathBuf::from(dir);
        let v = steppick::pick(f, spec, &dir.join("extract"))?;
        steppick::write(&v, &dir.join("input"))?;
        println!("{}", v.src);
        return Ok(true);
    }
    let install = PathBuf::from(std::env::var("RSF_MONO_INSTALL").unwrap_or(DEFAULT_INSTALL.into()));
    let started = std::time::Instant::now();
    let mono = Mono::open(&install)?;
    icalls::install(&mono);
    vport::install(&mono);
    vport_spawn::install(&mono);
    engine::install(&mono);
    steplog::install(&mono);
    eprintln!("mono up in {:?} ({})", started.elapsed(), install.display());
    if cmd == "randcheck" {
        let log = args.first().map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/botfarm/stepdiff/r4/rand.jsonl"), PathBuf::from);
        return randcheck::run(&mono, n, &log);
    }
    if cmd == "vector" {
        let f = args.first().ok_or("vector FN [N]")?;
        return vcmd::show(&mono, &vectors_root(), f, n as usize);
    }
    if cmd == "convs" {
        return convs::run(&mono, n.min(100_000), args.iter().any(|a| a == "-v"));
    }
    if cmd == "sysrandom" {
        return sysrandom::run(&mono, n);
    }
    if cmd == "steprun" {
        let f = args.first().ok_or("steprun FN [N] (after rsre steptrace; RSF_MONO_MANAGED = its overlay)")?;
        let sites = std::env::var("RSF_STEP_SITES").map_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/stepdiff/26139947/sites.json"), PathBuf::from);
        return stepvanilla::run(&mono, &vectors_root(), f, &sites, n as usize);
    }
    if cmd == "stepdiff" {
        let [f, dir] = args.as_slice() else { return Err("stepdiff FN DIR (tools/stepdiff.sh runs it)".into()) };
        return stepdiff::run(&mono, f, std::path::Path::new(dir));
    }
    if cmd == "itemgen" {
        return itemgen::run(&mono, args);
    }
    if cmd == "synth" {
        return synth::run(&mono, args);
    }
    if cmd == "recheck" {
        return recheck::run(&mono, n, args);
    }
    if cmd == "vfuzz" {
        return vfuzz::run(&mono, &vectors_root(), n, args);
    }
    if cmd == "vectors" {
        let verbose = args.iter().any(|a| a == "-v");
        let only = args.into_iter().filter(|a| a != "-v").collect();
        return vcmd::run(&mono, &vectors_root(), only, verbose);
    }
    let all = cases::all();
    let picked: Vec<&Case> = all.iter().filter(|c| args.is_empty() || args.iter().any(|a| a == c.name)).collect();
    let mut bound = Vec::new();
    for c in picked {
        let t = std::time::Instant::now();
        bound.push(Bound::new(&mono, c)?);
        eprintln!("{}: bound in {:?}", c.name, t.elapsed());
    }
    match cmd.as_str() {
        "check" => Ok(bound.iter().map(report::check).fold(true, |a, b| a & b)),
        "fuzz" => Ok(bound.iter().enumerate().map(|(i, b)| report::fuzz(b, n, i as u64)).fold(true, |a, b| a & b)),
        "bench" => report::bench(&mono, &bound, n),
        "floatcheck" => report::floatcheck(&bound),
        _ => Err(format!("unknown command {cmd}")),
    }
}

/// The repo's data/vectors (this binary lives at tools/mono-oracle/target/<profile>/).
fn vectors_root() -> PathBuf {
    match std::env::var_os("RSF_VECTORS_ROOT") {
        Some(p) => p.into(),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors"),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("mono-oracle: {e}");
            ExitCode::from(2)
        }
    }
}
