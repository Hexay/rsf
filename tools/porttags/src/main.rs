//! `/// port:` fn coverage tooling (docs/net/REPLAY.md § Selective gate) and the pins ratchet
//! (§ Pins ratchet). Run at the repo top.
//!
//! ```text
//! porttags lint [--fix]                          every non-const port fn of rsf-server carries #[hit]
//! porttags select [--base REV] [--head REV] [-v] regress entries the diff merge-base(REV, head)..head can move
//! porttags pins [--base REV]                     pinned vanilla methods: no unjustified additions since merge-base
//! ```
//! `select` prints `ALL` or the entry names; without `--head` it diffs the working tree (untracked
//! files included). `--base` defaults to origin/master.

mod cover;
mod deps;
mod diff;
mod fns;
mod graph;
mod inputs;
mod io;
mod lint;
#[cfg(test)]
mod pin_tests;
mod pin_sections;
mod pins;
mod select;
#[cfg(test)]
mod tests;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let val = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).map(String::as_str);
    let base = val("--base").unwrap_or("origin/master");
    let res = match args.first().map(String::as_str) {
        Some("lint") => lint::lint(has("--fix")),
        Some("select") => select::select(base, val("--head"), has("-v")),
        Some("pins") => pins::pins(base),
        _ => Err("usage: porttags lint [--fix] | select [--base REV] [--head REV] [-v] | pins [--base REV]".into()),
    };
    match res {
        Ok(c) => ExitCode::from(c),
        Err(e) => {
            eprintln!("porttags: {e}");
            ExitCode::from(2)
        }
    }
}
