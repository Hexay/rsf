//! `/// port:` fn coverage tooling (docs/net/REPLAY.md § Selective gate). Run at the repo top.
//!
//! ```text
//! porttags lint [--fix] [--base REV]             every non-const port fn of rsf-server carries #[hit];
//!                                                new ones vanilla calls have vectors (vectors.rs)
//! porttags select [--base REV] [--head REV] [-v] [--vectors STATUS]
//!                                                regress entries the diff merge-base(REV, head)..head can move
//! ```
//! `select` prints `ALL` or the entry names; without `--head` it diffs the working tree (untracked
//! files included). `--base` defaults to origin/master.

mod deps;
mod diff;
mod fns;
mod graph;
mod lint;
mod select;
mod vectors;
#[cfg(test)]
mod tests;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let val = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).map(String::as_str);
    let res = match args.first().map(String::as_str) {
        Some("lint") => lint::lint(has("--fix"), val("--base").unwrap_or("origin/master")),
        Some("select") => select::select(val("--base").unwrap_or("origin/master"), val("--head"), has("-v"), val("--vectors")),
        _ => Err("usage: porttags lint [--fix] [--base REV] | select [--base REV] [--head REV] [-v] [--vectors STATUS]".into()),
    };
    match res {
        Ok(c) => ExitCode::from(c),
        Err(e) => {
            eprintln!("porttags: {e}");
            ExitCode::from(2)
        }
    }
}
