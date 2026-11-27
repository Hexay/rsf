//! `replay regress`: pinned botfarm/repro windows replayed as a ratcheted regression set
//! (docs/net/replay/REGRESS.md § Regression set).
//!
//! ```text
//! replay regress pin <run-dir> <name> [--map F] [--colliders F] [--note TEXT] [--area A] [--from-mark L --to-mark L]
//! replay regress run [name… | --quick AREA] [--update | --accept REASON] [-j N] [--timeout S]
//! replay regress run [name…] --canary <default | archetypes=N,resources=N,entities=N,uidbase=K> [-j N]
//! replay regress prune [--keep N]
//! replay regress checkpoint <entry> (--before <secs | #action> [--user U] | --at-firstdiv) [--span S]
//! replay regress compare <entry@k>
//! replay regress mine <entry>      # this checkout's newest run dir of it (`rundir.rs`)
//! ```
//! `--canary`: order-dependence check (`canary.rs`), not part of a normal run. Every `run` ends
//! with a prune (`--keep N`, default 3, or `RSF_REGRESS_KEEP`; leased runs stay: `lease.rs`). `--timeout S` (default 600) kills
//! an entry's replay and reports it ERROR. Outcomes are cached per binary and inputs (`cache.rs`):
//! `--fresh` replays anyway; `--cached-only` exits 3 without replaying when any entry misses.

mod cache;
mod canary;
mod checkpoint;
mod child;
mod entry;
mod kicks;
mod lease;
mod outcome;
mod pin;
mod prune;
mod rmguard;
mod run;
pub mod rundir;
mod sendcount;
mod slot;
mod span;

use std::process::ExitCode;

/// Entries, one `<name>.toml` each.
const ENTRIES: &str = "data/regress";
/// Pinned captures, `<name>/`, and each run's replay output (`rundir.rs`).
const STORE: &str = "out/regress";
const DEFAULT_JOBS: usize = 4;

pub fn main(args: Vec<String>) -> ExitCode {
    let res = match args.first().map(String::as_str) {
        Some("pin") => pin::pin(&args[1..]).map(|()| 0),
        Some("run") => run::run_all(&args[1..]),
        Some("checkpoint") => checkpoint::checkpoint(&args[1..]).map(|()| 0),
        Some("compare") => checkpoint::compare(&args[1..]).map(|()| 0),
        Some("mine") => rundir::print_own(&args[1..]).map(|()| 0),
        Some("key") => cache::print_keys(&args[1..]),
        Some("prune") => parse_flags(&args[1..], &[]).and_then(|(_, f)| keep_flag(&f)).map(|keep| {
            println!("regress: pruned {} old outputs", prune::prune_store(keep));
            0
        }),
        _ => Err("usage: replay regress pin <run-dir> <name> [--map F] … | run [name…] [--update | --accept REASON] [--fresh | --cached-only] [-j N] [--keep N] | prune [--keep N] | checkpoint <entry> (--before <secs | #N> | --at-firstdiv) [--span S] | compare <entry@k> | mine <entry> | key <name…>".into()),
    };
    match res {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("regress: {e}");
            ExitCode::from(2)
        }
    }
}

type Flags = Vec<(String, String)>;

/// `--k v` pairs and positionals; `switches` take no value.
pub(crate) fn parse_flags(args: &[String], switches: &[&str]) -> Result<(Vec<String>, Flags), String> {
    let (mut pos, mut flags) = (Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.strip_prefix("--").or_else(|| a.strip_prefix('-')) {
            Some(k) if switches.contains(&k) => flags.push((k.to_owned(), String::new())),
            Some(k) => flags.push((k.to_owned(), it.next().ok_or(format!("{a} needs a value"))?.clone())),
            None => pos.push(a.clone()),
        }
    }
    Ok((pos, flags))
}

/// Runs kept per entry by the prune: `--keep N`, else `RSF_REGRESS_KEEP`, else 3.
fn keep_flag(flags: &[(String, String)]) -> Result<usize, String> {
    match flag(flags, "keep").map(str::to_owned).or_else(|| std::env::var("RSF_REGRESS_KEEP").ok()) {
        Some(s) => s.parse().map_err(|e| format!("--keep {s}: {e}")),
        None => Ok(prune::DEFAULT_KEEP),
    }
}

pub(crate) fn flag<'a>(flags: &'a [(String, String)], k: &str) -> Option<&'a str> {
    flags.iter().rev().find(|f| f.0 == k).map(|f| f.1.as_str())
}
