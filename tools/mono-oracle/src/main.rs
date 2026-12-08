//! Differential oracle: vanilla's own managed methods, run by Unity's Mono embedded in-process,
//! against our ports. See research/mono-oracle.md.
//!
//! usage: mono-oracle check|fuzz [N]|bench|floatcheck [case…]
//!   RSF_MONO_INSTALL = the Rust install to read Mono + Managed from (default build 26139947's).

mod cases;
mod codec;
mod icalls;
mod inputs;
mod mono;
mod oracle;
mod report;
mod rows;
mod unity_cases;

use std::path::PathBuf;
use std::process::ExitCode;

use cases::Case;
use mono::Mono;
use oracle::Bound;

const DEFAULT_INSTALL: &str = "/srv/agents/work/rust-builds/26139947";

fn run() -> Result<bool, String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return Err("usage: mono-oracle check|fuzz [N]|bench|floatcheck [case…]".into());
    }
    let cmd = args.remove(0);
    let n = match args.first().and_then(|a| a.parse::<u64>().ok()) {
        Some(n) => {
            args.remove(0);
            n
        }
        None => 200_000,
    };
    let install = PathBuf::from(std::env::var("RSF_MONO_INSTALL").unwrap_or(DEFAULT_INSTALL.into()));
    let started = std::time::Instant::now();
    let mono = Mono::open(&install)?;
    icalls::install(&mono);
    eprintln!("mono up in {:?} ({})", started.elapsed(), install.display());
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
