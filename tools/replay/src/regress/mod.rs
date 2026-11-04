//! `replay regress`: pinned botfarm/repro windows replayed as a ratcheted regression set
//! (docs/net/REPLAY.md § Regression set).
//!
//! ```text
//! replay regress pin <run-dir> <name> [--map F] [--colliders F] [--note TEXT] [--from-mark L --to-mark L]
//! replay regress run [name…] [--update | --accept REASON] [-j N]
//! replay regress run [name…] --canary <default | archetypes=N,resources=N,entities=N,uidbase=K> [-j N]
//! ```
//! `--canary`: order-dependence check (`canary.rs`), not part of a normal run.

mod canary;
mod entry;
mod outcome;
mod pin;
mod run;

use std::process::ExitCode;

/// Entries, one `<name>.toml` each.
const ENTRIES: &str = "data/regress";
/// Pinned captures, `<name>/`, and each run's replay output, `<name>/last/`.
const STORE: &str = "out/regress";
const DEFAULT_JOBS: usize = 4;

pub fn main(args: Vec<String>) -> ExitCode {
    let res = match args.first().map(String::as_str) {
        Some("pin") => pin::pin(&args[1..]).map(|()| true),
        Some("run") => run::run_all(&args[1..]),
        _ => Err("usage: replay regress pin <run-dir> <name> [--map F] … | run [name…] [--update | --accept REASON] [-j N]".into()),
    };
    match res {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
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

pub(crate) fn flag<'a>(flags: &'a [(String, String)], k: &str) -> Option<&'a str> {
    flags.iter().rev().find(|f| f.0 == k).map(|f| f.1.as_str())
}
